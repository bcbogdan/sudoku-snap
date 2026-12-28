import { crc32 } from 'node:zlib';

/** Written from `docs/backup-format.md`, not from the core, so the two check each other. */
export class BackupFile {
  private readonly parts: Buffer[] = [Buffer.from('\x89SUDOKU\n\x01\0\0\0', 'latin1')];
  private readonly counts = { puzzles: 0, photos: 0, attempts: 0, unreadable: 0 };

  constructor(createdAt: number) {
    this.block('H', { createdAt });
  }
  puzzle(record: object) {
    this.block('P', record);
    this.counts.puzzles++;
  }
  attempt(record: object) {
    this.block('A', record);
    this.counts.attempts++;
  }
  photo(puzzleId: string, type: string, bytes: Uint8Array) {
    this.block('I', { puzzleId, type }, bytes);
    this.counts.photos++;
  }
  finish(): Buffer {
    this.block('E', this.counts);
    return Buffer.concat(this.parts);
  }
  private block(kind: string, record: object, data: Uint8Array = new Uint8Array()) {
    const json = Buffer.from(JSON.stringify(record));
    const head = Buffer.alloc(9);
    head.write(kind, 'latin1');
    head.writeUInt32LE(json.length, 1);
    head.writeUInt32LE(data.length, 5);
    const checksum = Buffer.alloc(4);
    checksum.writeUInt32LE(crc32(data, crc32(json, crc32(head))));
    this.parts.push(head, json, Buffer.from(data), checksum);
  }
}
