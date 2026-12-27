import { type Random } from './random';

function table(
  rows: number,
  columns: number,
  size: number,
  content: (row: number, column: number) => string = () => '',
  style: (row: number, column: number) => string = () => '',
) {
  const cells = Array.from({ length: rows * columns }, (_, at) => {
    const [row, column] = [Math.floor(at / columns), at % columns];
    return `<i style="${style(row, column)}">${content(row, column)}</i>`;
  });
  return `<div style="display:grid;grid-template:repeat(${rows},${size}px)/repeat(${columns},${size}px);border:4px solid #111">${cells.join('')}</div>`;
}

const page = (body: string, background = '#f4f1ea') =>
  `<!doctype html><style>
    body { margin: 0; height: 1100px; display: grid; place-items: center; background: ${background}; font: 28px/1.4 sans-serif; color: #111 }
    i { border: 1px solid #111; font-style: normal; display: grid; place-items: center }
    p { width: 720px; margin: 0 }
  </style>${body}`;

/** Pages a scanner must refuse, by name. */
export function negativePages(random: Random): Record<string, string> {
  const digit = () => String(1 + Math.floor(random() * 9));
  const sometimes = () => (random() < 0.4 ? digit() : '');
  const dark = 'background:#111';
  return {
    'paper-on-table': page(
      '<div style="width:640px;height:860px;background:#f7f4ec;transform:rotate(4deg)"></div>',
      '#4a382c',
    ),
    'text-page': page(
      `<p>${'Numbers one to nine are written in the squares of a puzzle. '.repeat(14)}</p>`,
    ),
    'framed-text': page(
      `<p style="border:6px solid #111;padding:40px;box-sizing:border-box;height:720px">${'Bring 2 eggs, 3 pears and 9 plums. '.repeat(12)}</p>`,
    ),
    calendar: page(table(6, 7, 105, (row, column) => String(7 * row + column + 1))),
    chessboard: page(table(8, 8, 90, undefined, (row, column) => ((row + column) % 2 ? dark : ''))),
    crossword: page(table(13, 13, 56, undefined, () => (random() < 0.2 ? dark : ''))),
    'sudoku-6x6': page(
      table(
        6,
        6,
        120,
        sometimes,
        (row, column) =>
          `font-size:64px;${row % 2 === 0 ? 'border-top-width:5px;' : ''}${column % 3 === 0 ? 'border-left-width:5px' : ''}`,
      ),
    ),
    'sudoku-12x12': page(table(12, 12, 60, sometimes)),
    'sudoku-16x16': page(table(16, 16, 46, sometimes)),
    'number-table': page(table(18, 9, 52, () => digit() + digit())),
    'empty-9x9': page(table(9, 9, 80)),
    'picture-frame': page(
      '<div style="width:600px;height:600px;border:40px solid #222;background:radial-gradient(#9cc,#368)"></div>',
    ),
  };
}
