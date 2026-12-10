// Optional authoring step. Committed ICO/PNGs are sufficient for Cargo builds.
const fs = require('node:fs');
const path = require('node:path');
const { Resvg } = require('@resvg/resvg-js');
const root = path.resolve(__dirname, '../assets/branding');
const moon = fs.readFileSync(path.join(root, 'crescent-moon.svg'), 'utf8').match(/d="([^"]+)"/)[1];
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const images = sizes.map(size => {
  const threadWidth = size <= 24 ? 0.55 : 0.28;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 200 200">
    <defs>
      <linearGradient id="tile" x1="0" y1="0" x2=".85" y2="1">
        <stop offset="0" stop-color="#1b1f29"/>
        <stop offset="1" stop-color="#0b0d12"/>
      </linearGradient>
      <radialGradient id="glow" cx="50%" cy="52%" r="44%">
        <stop offset="0" stop-color="#fed285" stop-opacity=".24"/>
        <stop offset="1" stop-color="#fed285" stop-opacity="0"/>
      </radialGradient>
      <linearGradient id="moon" x1="6" y1="4" x2="21" y2="36" gradientUnits="userSpaceOnUse">
        <stop offset="0" stop-color="#fffef2"/>
        <stop offset=".35" stop-color="#fed586"/>
        <stop offset=".72" stop-color="#e5983e"/>
        <stop offset="1" stop-color="#b86c28"/>
      </linearGradient>
      <linearGradient id="rim" x1="4" y1="6" x2="21" y2="36" gradientUnits="userSpaceOnUse">
        <stop offset="0" stop-color="#ffffff" stop-opacity=".85"/>
        <stop offset=".5" stop-color="#ffffff" stop-opacity=".28"/>
        <stop offset="1" stop-color="#ffffff" stop-opacity=".08"/>
      </linearGradient>
      <linearGradient id="char" x1="12" y1="13" x2="18" y2="33" gradientUnits="userSpaceOnUse">
        <stop offset="0" stop-color="#efe7fa"/>
        <stop offset=".45" stop-color="#9e83b8"/>
        <stop offset="1" stop-color="#453359"/>
      </linearGradient>
    </defs>
    <rect x="6" y="6" width="188" height="188" rx="46" fill="url(#tile)"/>
    <circle cx="100" cy="104" r="76" fill="url(#glow)"/>
    <rect x="7.5" y="7.5" width="185" height="185" rx="44.5" fill="none" stroke="#4a5368" stroke-opacity=".62" stroke-width="3.2"/>
    <g transform="translate(36 12) scale(4.4)">
      <path d="${moon}" fill="url(#moon)"/>
      <path d="${moon}" fill="none" stroke="url(#rim)" stroke-width=".55"/>
      <g fill="url(#char)">
        <circle cx="14.2" cy="16.4" r="2.75"/>
        <path d="M12.6 19.3 C14.6 18.8 16.5 19.7 17.2 21.8 L18.4 25.4 C18.8 26.5 18.2 27.6 17.2 27.9 L17.9 32.3 C18.0 33.1 17.3 33.7 16.6 33.5 C16.0 33.3 15.6 32.7 15.6 32.0 L15.2 27.7 C13.2 27.7 11.7 26.8 11.4 25.4 C11.1 23.6 11.5 20.5 12.6 19.3 Z"/>
      </g>
      <line x1="20.7" y1="4.4" x2="23.4" y2="11.4" stroke="#ffd894" stroke-opacity=".72" stroke-width="${threadWidth}" stroke-linecap="round"/>
      <path d="M23.4 9.0 L24.2 10.7 L25.9 11.4 L24.2 12.1 L23.4 13.8 L22.6 12.1 L20.9 11.4 L22.6 10.7 Z" fill="#fff5cc"/>
    </g>
    </svg>`;
  const png = new Resvg(svg, { font: { loadSystemFonts: false } }).render().asPng();
  if (size === 256) fs.writeFileSync(path.join(root, 'app-icon.png'), png);
  return png;
});
const header = Buffer.alloc(6 + 16 * sizes.length);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(sizes.length, 4);
let offset = header.length;
images.forEach((png, i) => {
  const entry = 6 + 16 * i;
  header[entry] = header[entry + 1] = sizes[i] === 256 ? 0 : sizes[i];
  header.writeUInt16LE(1, entry + 4);
  header.writeUInt16LE(32, entry + 6);
  header.writeUInt32LE(png.length, entry + 8);
  header.writeUInt32LE(offset, entry + 12);
  offset += png.length;
});
fs.writeFileSync(path.join(root, 'horizon.ico'), Buffer.concat([header, ...images]));
console.log(`Prepared Horizon crescent icon (${sizes.join(', ')}px).`);
