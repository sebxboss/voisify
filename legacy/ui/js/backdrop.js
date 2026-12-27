// The current song's artwork behind everything: blurred, tinted and darkened once per song into a still picture.
// A live CSS blur would cost graphics power on every frame; this costs nothing after it is drawn.
import { $, h } from './ui.js';
import { store } from './store.js';

const root = $('#backdrop'), SIZE = 640;                    // blurred anyway: more pixels would only cost memory
let url = null, image = null, canvas = null;

function paint(c) {
  const { blur, purple, brightness } = store.backdrop, x = c.getContext('2d', { willReadFrequently: true }), px = blur * .256, edge = px * 2;
  c.width = c.height = SIZE;
  x.filter = px ? `blur(${px}px)` : 'none';
  x.drawImage(image, -edge, -edge, SIZE + edge * 2, SIZE + edge * 2);          // larger than the canvas: a blur fades out at the edges
  x.filter = 'none';
  x.globalAlpha = purple / 100; x.fillStyle = '#8B5CF6';
  x.globalCompositeOperation = 'multiply'; x.fillRect(0, 0, SIZE, SIZE);         // bright covers turn purple too
  x.globalAlpha = purple / 100; x.globalCompositeOperation = 'color'; x.fillRect(0, 0, SIZE, SIZE);
  x.globalAlpha = 1 - (.1 + brightness * .007); x.globalCompositeOperation = 'source-over'; x.fillStyle = '#07060B'; x.fillRect(0, 0, SIZE, SIZE);
}

export function showArtwork(next) {
  if (next === url) return;
  url = next;
  if (!next) { image = canvas = null; root.replaceChildren(); document.body.classList.remove('art-on'); return; }
  const i = new Image();
  i.onload = () => {
    if (url !== next) return;                                                  // skipped on before it arrived
    image = i;
    const old = canvas; canvas = h('canvas', {});
    paint(canvas); root.append(canvas);
    setTimeout(() => { old?.remove(); if (url) document.body.classList.add('art-on'); }, 300);                                      // after the fade
  };
  i.onerror = () => { if (url === next) showArtwork(null); };
  i.src = next;
}
export const repaint = () => canvas && paint(canvas);
