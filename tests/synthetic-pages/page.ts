import { between, pick, type Random } from './random';

export interface Damage {
  /** Shows the table around the sheet of paper. */
  table?: boolean;
  /** Clockwise degrees, from a range; mirrored to the left half of the time below 45. */
  turn?: [number, number];
  perspective?: boolean;
  shadow?: boolean;
  /** Pixels, from a range. */
  blur?: [number, number];
  noise?: boolean;
  curl?: boolean;
  dark?: boolean;
  highlights?: boolean;
  small?: boolean;
  text?: boolean;
  width?: number;
  /** Boxes and a title bar that share the grid's outer line. */
  crowded?: boolean;
  /** Gray digits and light, dotted inner rules. */
  faint?: boolean;
  glare?: boolean;
  /** The grid almost fills the picture. */
  tight?: boolean;
  /** JPEG quality. */
  quality?: number;
}

const words =
  'every row column and box must hold each number once start with the easy ones then look for pairs answers on page printed weekly for readers who enjoy a quiet puzzle'.split(
    ' ',
  );

function paragraph(random: Random, count: number) {
  return Array.from({ length: count }, () => pick(random, words)).join(' ');
}

export function pageHtml(puzzle: number[][], font: string, damage: Damage, random: Random) {
  const width = damage.width ?? Math.round(between(random, 800, 1300));
  const height = Math.round(width * between(random, 1.1, 1.35));
  const sheet = damage.table ? 0.84 * width : width;
  const share = damage.small
    ? 0.55
    : damage.crowded
      ? 0.7
      : damage.tight
        ? 0.955
        : between(random, 0.76, 0.88);
  const grid = sheet * share;
  const cell = grid / 9;
  const ink = damage.dark
    ? '#f2f2f2'
    : damage.faint
      ? pick(random, ['#777', '#8a7f78', '#c0606a'])
      : pick(random, ['#111', '#222', '#1c2a4a', '#7a1420']);
  const paper = damage.dark
    ? pick(random, ['#101114', '#1b1d22', '#22262e'])
    : pick(random, ['#fff', '#f6f1e4', '#e9e6dd', '#ddd8cb']);
  const thin = `${Math.max(1, cell * between(random, 0.012, 0.03))}px`;
  const thick = `${Math.max(2, cell * between(random, 0.04, 0.09))}px`;
  const rule = damage.faint
    ? pick(random, ['#aaa', '#b5b5b5'])
    : damage.dark
      ? pick(random, ['#888', '#aaa'])
      : pick(random, [ink, '#555', '#777']);
  const chosen = [Math.floor(random() * 9), Math.floor(random() * 9)];
  const weight = pick(random, [400, 400, 600, 700]);

  const cells = puzzle.flatMap((row, y) =>
    row.map((digit, x) => {
      const edge = (at: number, side: string) =>
        `border-${side}:${at % 3 === 0 ? thick : thin} ${damage.faint && at % 3 ? 'dotted' : 'solid'} ${at % 3 === 0 ? ink : rule};`;
      const last = (x === 8 ? edge(9, 'right') : '') + (y === 8 ? edge(9, 'bottom') : '');
      const related = x === chosen[0] || y === chosen[1];
      const tint = damage.highlights
        ? x === chosen[0] && y === chosen[1]
          ? 'background:#ffc83d;'
          : related
            ? 'background:#dbe9ff;'
            : digit
              ? 'background:#ececec;'
              : ''
        : '';
      return `<i style="${edge(x, 'left')}${edge(y, 'top')}${last}${tint}">${digit || ''}</i>`;
    }),
  );
  const [low, high] = damage.turn ?? (damage.tight ? [-0.6, 0.6] : [-1.5, 1.5]);
  const turn = between(random, low, high) * (low > 0 && low < 45 && random() < 0.5 ? -1 : 1);
  const lean = damage.perspective
    ? `perspective(${2.2 * width}px) rotateX(${between(random, 8, 24)}deg) rotateY(${between(random, -16, 16)}deg)`
    : '';
  const shadow = damage.shadow
    ? `<div style="position:absolute;inset:0;background:linear-gradient(${between(random, 0, 360)}deg,
        rgb(0 0 0/${between(random, 0.35, 0.6)}) ${between(random, 25, 45)}%, transparent ${between(random, 48, 70)}%)"></div>`
    : '';
  const glare = damage.glare
    ? `<div style="position:absolute;inset:0;background:radial-gradient(circle at ${between(random, 25, 75)}% ${between(random, 30, 70)}%,
        rgb(255 255 255/0.8), transparent ${between(random, 25, 45)}%)"></div>`
    : '';
  const box = `border:${thick} solid ${ink};box-sizing:border-box`;
  const crowd = (inner: string) =>
    damage.crowded
      ? `<div style="display:grid;grid-template-columns:${grid}px ${sheet * 0.2}px">
          <b style="background:${ink};color:${paper};grid-column:1/3;font-size:${cell * 0.5}px">Sudoku</b>
          ${inner}<div style="${box};border-left:0;overflow:hidden">${paragraph(random, 60)}</div>
          <div style="${box};border-top:0;grid-column:1/3">${paragraph(random, 20)}</div>
        </div>`
      : inner;
  const boards = `repeating-linear-gradient(${between(random, 0, 180)}deg, #6d4c33 0 ${cell * 0.9}px, #4d3423 ${cell * 0.95}px ${cell}px)`;
  const seed = Math.floor(random() * 1000);
  const filters = [
    damage.curl ? 'url(#curl)' : '',
    damage.blur ? `blur(${between(random, ...damage.blur)}px)` : '',
  ].join(' ');
  const html = `<!doctype html><style>
    @font-face { font-family: Digits; src: url(data:font/ttf;base64,${font}); font-weight: 100 900 }
    body { margin: 0; width: ${width}px; height: ${height}px; overflow: hidden; position: relative;
      background: ${damage.table ? pick(random, ['#5a4030', '#33302e', '#8d7a66', '#3e4c59', boards]) : paper} }
    .scene { position: absolute; inset: 0; display: grid; place-items: center; filter: ${filters} }
    .sheet { width: ${sheet}px; height: ${damage.table ? sheet * 1.2 : height}px; background: ${paper};
      color: ${ink}; transform: ${lean} rotate(${turn}deg); box-sizing: border-box; display: flex;
      flex-direction: column; align-items: center; justify-content: center; gap: ${cell * 0.4}px;
      font: ${cell * 0.3}px/1.3 serif }
    .sheet p { width: ${grid}px; margin: 0 }
    .grid { display: grid; grid-template: repeat(9, ${cell}px) / repeat(9, ${cell}px) }
    .grid i { font: ${weight} ${cell * between(random, 0.5, 0.82)}px/1 Digits; display: grid; place-items: center;
      font-variant-numeric: lining-nums; box-sizing: border-box; overflow: hidden }
  </style>
  <svg width="0" height="0" style="position:absolute">
    <filter id="curl" x="0" y="0" width="1" height="1">
      <feTurbulence type="fractalNoise" baseFrequency="${2.2 / width}" numOctaves="1" seed="${seed}"/>
      <feDisplacementMap in="SourceGraphic" scale="${cell * 1.1}" xChannelSelector="R" yChannelSelector="G"/>
    </filter>
    <filter id="grain" x="0" y="0" width="1" height="1">
      <feTurbulence type="fractalNoise" baseFrequency="0.8" numOctaves="2" seed="${seed}"/>
      <feColorMatrix values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  1.2 0 0 0 -0.45"/>
    </filter>
  </svg>
  <div class="scene"><div class="sheet">
    ${damage.text ? `<p>${paragraph(random, 30)}</p>` : `<p style="font-size:${cell * 0.5}px">Sudoku ${Math.floor(random() * 400)}</p>`}
    ${crowd(`<div class="grid">${cells.join('')}</div>`)}
    ${damage.text ? `<p>${paragraph(random, 45)}</p>` : ''}
  </div></div>
  ${shadow}${glare}
  ${damage.noise ? '<div style="position:absolute;inset:0;filter:url(#grain);opacity:0.5"></div>' : ''}`;
  return { html, width, height };
}
