import type CV from '@techstark/opencv-js';
import { hasDarkBackground } from './image-polarity';

type Point = { x: number; y: number };
export type Corners = [topLeft: Point, topRight: Point, bottomRight: Point, bottomLeft: Point];

// Share of the 144 internal cell edges a real grid must show. Kept low because
// thresholding can erase faint rules; a page or picture frame shows almost none.
const minimumGridSupport = 0.4;

// Null when rotation makes the upright order ambiguous.
export function orderCorners(points: readonly Point[]): Corners | null {
  if (points.length !== 4) return null;
  const by = (score: (point: Point) => number) =>
    points.reduce((best, point) => (score(point) < score(best) ? point : best));
  const corners: Corners = [
    by(({ x, y }) => x + y),
    by(({ x, y }) => y - x),
    by(({ x, y }) => -x - y),
    by(({ x, y }) => x - y),
  ];
  return new Set(corners).size === 4 ? corners : null;
}

export function warpToGrid(
  cv: typeof CV,
  source: CV.Mat,
  target: CV.Mat,
  corners: Corners,
  interpolation = cv.INTER_LINEAR,
) {
  const from = cv.matFromArray(
    4,
    1,
    cv.CV_32FC2,
    corners.flatMap(({ x, y }) => [x, y]),
  );
  const to = cv.matFromArray(4, 1, cv.CV_32FC2, [0, 0, 899, 0, 899, 899, 0, 899]);
  const transform = cv.getPerspectiveTransform(from, to);
  try {
    cv.warpPerspective(source, target, transform, new cv.Size(900, 900), interpolation);
  } finally {
    from.delete();
    to.delete();
    transform.delete();
  }
}

// Leaves gray in the polarity used for detection so extraction uses the same ink.
export function detectGrid(cv: typeof CV, gray: CV.Mat): Point[] {
  const blur = new cv.Mat();
  const binary = new cv.Mat();
  try {
    if (hasDarkBackground(gray.data, gray.cols, gray.rows)) cv.bitwise_not(gray, gray);
    // Absolute brightness also describes shadowed paper; try the other polarity
    // only if the preferred one cannot supply a qualifying grid contour.
    for (let attempt = 0; attempt < 2; attempt++) {
      if (attempt) cv.bitwise_not(gray, gray);
      cv.GaussianBlur(gray, blur, new cv.Size(5, 5), 0);
      cv.adaptiveThreshold(
        blur,
        binary,
        255,
        cv.ADAPTIVE_THRESH_GAUSSIAN_C,
        cv.THRESH_BINARY_INV,
        31,
        9,
      );
      const points = bestGrid(cv, binary);
      if (points) return points;
    }
    return [];
  } finally {
    blur.delete();
    binary.delete();
  }
}

// Large convex quadrilaterals, largest first. Includes nested outlines: a sheet of
// paper photographed on a table encloses the grid printed on it.
export function findQuadrilaterals(cv: typeof CV, binary: CV.Mat): Point[][] {
  const contours = new cv.MatVector();
  const hierarchy = new cv.Mat();
  // Low enough for a puzzle that fills only part of a newspaper page.
  const minimumArea = binary.cols * binary.rows * 0.02;
  const found: { area: number; points: Point[] }[] = [];
  try {
    cv.findContours(binary, contours, hierarchy, cv.RETR_LIST, cv.CHAIN_APPROX_SIMPLE);
    for (let i = 0; i < contours.size(); i++) {
      const contour = contours.get(i);
      const approx = new cv.Mat();
      try {
        const area = cv.contourArea(contour);
        if (area <= minimumArea) continue;
        cv.approxPolyDP(contour, approx, 0.02 * cv.arcLength(contour, true), true);
        if (approx.rows === 4 && cv.isContourConvex(approx))
          found.push({
            area,
            points: Array.from({ length: 4 }, (_, j) => ({
              x: approx.data32S[j * 2],
              y: approx.data32S[j * 2 + 1],
            })),
          });
      } finally {
        contour.delete();
        approx.delete();
      }
    }
    return found.sort((a, b) => b.area - a.area).map(({ points }) => points);
  } finally {
    contours.delete();
    hierarchy.delete();
  }
}

function bestGrid(cv: typeof CV, binary: CV.Mat): Point[] | null {
  const flat = new cv.Mat();
  try {
    let best: { points: Point[]; support: number } | null = null;
    for (const points of findQuadrilaterals(cv, binary).slice(0, 12)) {
      const corners = orderCorners(points);
      // Keep an ambiguous outline so the caller can ask for an upright photo.
      if (!corners) {
        best ??= { points, support: 0 };
        continue;
      }
      warpToGrid(cv, binary, flat, corners, cv.INTER_NEAREST);
      const support = gridSupport(flat);
      // A border yields nested inner and outer outlines; prefer the larger one
      // unless a smaller one is clearly more grid-like.
      if (support >= minimumGridSupport && support > (best?.support ?? 0) + 0.1)
        best = { points, support };
    }
    return best?.points ?? null;
  } finally {
    flat.delete();
  }
}

function gridSupport(flat: CV.Mat): number {
  let supported = 0;
  for (let line = 1; line < 9; line++)
    for (let cell = 0; cell < 9; cell++)
      for (const horizontal of [true, false])
        if (gridLine(flat, horizontal, line * 100, cell * 100 + 15, cell * 100 + 85) !== null)
          supported++;
  return supported / 144;
}

function gridLine(ink: CV.Mat, horizontal: boolean, nominal: number, start: number, end: number) {
  const data = ink.data;
  let best = 0;
  let position = nominal;
  // A four-corner warp removes perspective, not paper curvature. Follow local
  // line support near each nominal boundary instead of clipping bowed cells.
  for (
    let candidate = Math.max(0, nominal - 22);
    candidate <= Math.min(899, nominal + 22);
    candidate++
  ) {
    let support = 0;
    for (let along = start; along < end; along++) {
      for (
        let across = Math.max(0, candidate - 2);
        across <= Math.min(899, candidate + 2);
        across++
      ) {
        const offset = horizontal ? across * ink.cols + along : along * ink.cols + across;
        if (data[offset]) {
          support++;
          break;
        }
      }
    }
    if (
      support > best ||
      (support === best && Math.abs(candidate - nominal) < Math.abs(position - nominal))
    ) {
      best = support;
      position = candidate;
    }
  }
  // Require broad support, but tolerate broken low-contrast grid lines.
  return best >= (end - start) * (2 / 3) ? position : null;
}

function cellLine(ink: CV.Mat, horizontal: boolean, nominal: number, start: number, end: number) {
  const found = gridLine(ink, horizontal, nominal, start, end);
  if (found !== null) return found;
  // Thresholding can erase faint internal rules. Interpolate their position
  // from observed rules, not the perfectly straight canonical grid.
  let before: { nominal: number; position: number } | undefined;
  let after: { nominal: number; position: number } | undefined;
  for (let index = Math.round(nominal / 100) - 1; index >= 0; index--) {
    const at = index * 100;
    const position = gridLine(ink, horizontal, at, start, end);
    if (position !== null) {
      before = { nominal: at, position };
      break;
    }
  }
  for (let index = Math.round(nominal / 100) + 1; index <= 9; index++) {
    const at = Math.min(899, index * 100);
    const position = gridLine(ink, horizontal, at, start, end);
    if (position !== null) {
      after = { nominal: at, position };
      break;
    }
  }
  if (!before || !after) return nominal;
  return Math.round(
    before.position +
      ((after.position - before.position) * (nominal - before.nominal)) /
        (after.nominal - before.nominal),
  );
}

export function cellBounds(ink: CV.Mat, index: number) {
  const column = (index % 9) * 100;
  const row = Math.floor(index / 9) * 100;
  const top = cellLine(ink, true, row, column + 15, column + 85);
  const bottom = cellLine(ink, true, Math.min(899, row + 100), column + 15, column + 85);
  const left = cellLine(ink, false, column, top + 15, bottom - 15);
  const right = cellLine(ink, false, Math.min(899, column + 100), top + 15, bottom - 15);
  return { top, bottom, left, right };
}

export function analyzeDigit(cv: typeof CV, ink: CV.Mat, index: number) {
  // Keep large glyphs intact; components touching this narrower crop are still
  // excluded because they can be grid lines connected to a digit.
  const { top, bottom, left, right } = cellBounds(ink, index);
  const roiWidth = right - left - 10;
  const roiHeight = bottom - top - 10;
  const roi = ink.roi(new cv.Rect(left + 5, top + 5, roiWidth, roiHeight));
  const labels = new cv.Mat();
  const stats = new cv.Mat();
  const centers = new cv.Mat();
  try {
    const count = cv.connectedComponentsWithStats(roi, labels, stats, centers, 8, cv.CV_32S);
    let selected = 0;
    let best = 0;
    let partialInk = false;
    const fragments: { label: number; x: number; y: number; w: number; h: number; area: number }[] =
      [];
    for (let k = 1; k < count; k++) {
      const x = stats.intAt(k, cv.CC_STAT_LEFT);
      const y = stats.intAt(k, cv.CC_STAT_TOP);
      const w = stats.intAt(k, cv.CC_STAT_WIDTH);
      const h = stats.intAt(k, cv.CC_STAT_HEIGHT);
      const area = stats.intAt(k, cv.CC_STAT_AREA);
      const centered =
        Math.abs(x + w / 2 - roiWidth / 2) <= 22 && Math.abs(y + h / 2 - roiHeight / 2) <= 22;
      const border = x <= 1 || y <= 1 || x + w >= roiWidth - 1 || y + h >= roiHeight - 1;
      // A centered, substantial partial glyph is not proof of a blank. Reject
      // lines/specks by shape and density, rather than flagging every ink pixel.
      if (
        border &&
        centered &&
        h >= 22 &&
        w >= 5 &&
        w <= roiWidth * 0.8 &&
        area >= 65 &&
        area / (w * h) >= 0.15
      )
        partialInk = true;
      if (!border && centered && h >= 5 && w >= 3 && area >= 20)
        fragments.push({ label: k, x, y, w, h, area });
      if (border || h < 22 || w < 5 || area < 65 || !centered) continue;
      if (area > best) {
        selected = k;
        best = area;
      }
    }
    if (!selected) return { digit: null, uncertain: partialInk };
    let x = stats.intAt(selected, cv.CC_STAT_LEFT);
    let y = stats.intAt(selected, cv.CC_STAT_TOP);
    let right = x + stats.intAt(selected, cv.CC_STAT_WIDTH);
    let bottom = y + stats.intAt(selected, cv.CC_STAT_HEIGHT);
    const members = new Set([selected]);
    // Preserve disconnected strokes, not just the largest component. Keep only
    // nearby interior pieces; copying labels below never invents bridging ink.
    const candidates = fragments.sort((a, b) => b.area - a.area).slice(0, 16);
    for (let pass = 0; pass < candidates.length; pass++) {
      let added = false;
      for (const piece of candidates) {
        if (members.has(piece.label)) continue;
        const dx = Math.max(0, piece.x - right, x - piece.x - piece.w);
        const dy = Math.max(0, piece.y - bottom, y - piece.y - piece.h);
        const nextX = Math.min(x, piece.x),
          nextY = Math.min(y, piece.y);
        const nextRight = Math.max(right, piece.x + piece.w),
          nextBottom = Math.max(bottom, piece.y + piece.h);
        if (
          Math.hypot(dx, dy) > 8 ||
          nextRight - nextX > roiWidth * 0.85 ||
          nextBottom - nextY > roiHeight * 0.9
        )
          continue;
        members.add(piece.label);
        x = nextX;
        y = nextY;
        right = nextRight;
        bottom = nextBottom;
        added = true;
      }
      if (!added) break;
    }
    const width = right - x;
    const height = bottom - y;
    const pixels = new Uint8ClampedArray(width * height * 4);
    for (let py = 0; py < height; py++)
      for (let px = 0; px < width; px++) {
        const offset = (py * width + px) * 4;
        const value = members.has(labels.intAt(y + py, x + px)) ? 0 : 255;
        pixels[offset] = value;
        pixels[offset + 1] = value;
        pixels[offset + 2] = value;
        pixels[offset + 3] = 255;
      }
    return { digit: { width, height, pixels }, uncertain: partialInk || members.size > 1 };
  } finally {
    roi.delete();
    labels.delete();
    stats.delete();
    centers.delete();
  }
}

export function extractDigit(cv: typeof CV, ink: CV.Mat, index: number) {
  return analyzeDigit(cv, ink, index).digit;
}

export function extractDigitCell(
  cv: typeof CV,
  ink: CV.Mat,
  index: number,
  recoveryInk: () => CV.Mat,
) {
  const primary = analyzeDigit(cv, ink, index);
  if (!primary.digit || !primary.uncertain) return primary;
  const recovered = analyzeDigit(cv, recoveryInk(), index);
  if (!recovered.digit || recovered.uncertain) return primary;
  const { width, height } = primary.digit;
  // A gentler threshold may reconnect faint strokes, but must not replace a
  // glyph with a smaller fragment or a much larger patch of background ink.
  if (
    recovered.digit.width < width ||
    recovered.digit.height < height ||
    recovered.digit.width > width * 1.5 ||
    recovered.digit.height > height * 1.5
  )
    return primary;
  return { digit: recovered.digit, uncertain: true };
}
