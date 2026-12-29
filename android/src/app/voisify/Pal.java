package app.voisify;

import android.graphics.Bitmap;

/** The colours, as on the PC: everything purple is one set of tones; a song's cover replaces their hue and strength, never their
 *  lightness, so text stays readable. */
final class Pal {
    static final int TEXT = 0xFFF5F3FF, BAD = 0xFFFF9AA5; private static final double[] OWN = lch(0x8B5CF6);
    final int bg, bg2, surface, deep, primary, electric, lavender, muted; final double hue, force;
    Pal(double hue, double force) { this.hue = hue; this.force = force; bg = t(0x07060B); bg2 = t(0x100C18); surface = t(0x171121); deep = t(0x4C1D95); primary = t(0x8B5CF6); electric = t(0xA855F7); lavender = t(0xC4B5FD); muted = t(0xBDB6CC); }
    static Pal purple() { return new Pal(OWN[2], 1); }
    private int t(int rgb) { if (hue == OWN[2] && force == 1) return 0xFF000000 | rgb; double[] c = lch(rgb); return rgb(c[0], c[1] * force, c[2] - OWN[2] + hue); }
    static int fade(int c, double a) { return c & 0xFFFFFF | (int) Math.round((c >>> 24) * a) << 24; }
    static int mix(int a, int b, double t) { int r = 0; for (int s = 0; s < 32; s += 8) r |= (int) Math.round((a >>> s & 255) + ((b >>> s & 255) - (a >>> s & 255)) * t) << s; return r; }

    static double[] lch(int c) { // OKLCH
        double[] v = new double[3]; for (int n = 0; n < 3; n++) { double x = (c >> 16 - 8 * n & 255) / 255.0; v[n] = x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4); }
        double x = Math.cbrt(0.4122214708 * v[0] + 0.5363325363 * v[1] + 0.0514459929 * v[2]), y = Math.cbrt(0.2119034982 * v[0] + 0.6806995451 * v[1] + 0.1073969566 * v[2]), z = Math.cbrt(0.0883024619 * v[0] + 0.2817188376 * v[1] + 0.6299787005 * v[2]);
        double a = 1.9779984951 * x - 2.4285922050 * y + 0.4505937099 * z, b = 0.0259040371 * x + 0.7827717662 * y - 0.8086757660 * z; return new double[] { 0.2104542553 * x + 0.7936177850 * y - 0.0040720468 * z, Math.hypot(a, b), Math.atan2(b, a) };
    }
    static int rgb(double l, double c, double h) {
        for (int n = 0; ; n++) {
            double a = c * Math.cos(h), b = c * Math.sin(h), x = Math.pow(l + 0.3963377774 * a + 0.2158037573 * b, 3), y = Math.pow(l - 0.1055613458 * a - 0.0638541728 * b, 3), z = Math.pow(l - 0.0894841775 * a - 1.2914855480 * b, 3);
            double[] v = { 4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z, -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z, -0.0041960863 * x - 0.7034186147 * y + 1.7076147010 * z }; boolean in = true; for (double q : v) in &= q > -0.0005 && q < 1.0005;
            if (!in && n < 24) { c *= 0.93; continue; } // too strong for a screen: weaker, not another colour
            int o = 0xFF; for (double q : v) { q = Math.max(0, Math.min(1, q)); o = o << 8 | (int) Math.round(255 * (q <= 0.0031308 ? q * 12.92 : 1.055 * Math.pow(q, 1 / 2.4) - 0.055)); } return o;
        }
    }
    /** The colour a cover is remembered by: the hue most of its strong pixels share. */
    static Pal of(Bitmap b) {
        double[] sum = new double[24], x = new double[24], y = new double[24]; double all = 0; int count = 0, step = Math.max(1, b.getWidth() / 24);
        for (int j = step / 2; j < b.getHeight(); j += step) for (int i = step / 2; i < b.getWidth(); i += step) { double[] c = lch(b.getPixel(i, j)); count++; if (c[0] < 0.18 || c[1] < 0.03) continue; double w = c[1] * Math.min(1, c[0] * 1.6); int k = (int) ((c[2] + Math.PI) / (2 * Math.PI) * 24) % 24; sum[k] += w; x[k] += w * c[1] * Math.cos(c[2]); y[k] += w * c[1] * Math.sin(c[2]); all += w; }
        if (all / Math.max(1, count) < 0.006) return new Pal(OWN[2], 0.25); // black and white
        int best = 0; double top = -1; for (int k = 0; k < 24; k++) { double s = sum[k] + 0.6 * (sum[(k + 1) % 24] + sum[(k + 23) % 24]); if (s > top) { top = s; best = k; } }
        double u = 0, v = 0, w = 0; for (int d = -1; d <= 1; d++) { int k = (best + d + 24) % 24; u += x[k]; v += y[k]; w += sum[k]; }
        return new Pal(Math.atan2(v, u), Math.max(0.45, Math.min(1.15, Math.hypot(u, v) / w / 0.2189 * 1.1)));
    }
}
