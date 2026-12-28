import assert from 'node:assert/strict';
import { afterEach, mock, test } from 'node:test';

const day = 24 * 60 * 60 * 1000;
let copies = 0;

/** Each page load starts afresh, which a new copy of the module stands in for. */
async function saveOnNewPage(storage: object, notes: Map<string, string>) {
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { storage } });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: (key: string) => notes.get(key) ?? null,
      setItem: (key: string, value: string) => notes.set(key, value),
    },
  });
  const { requestPersistentStorage } = (await import(
    `../lib/persistent-storage?copy=${copies++}`
  )) as typeof import('../lib/persistent-storage');
  const first = requestPersistentStorage();
  await requestPersistentStorage();
  mock.timers.tick(5000);
  await first;
}
afterEach(() => mock.timers.reset());

test('a save asks for persistent storage once, and again only after a month', async () => {
  mock.timers.enable({ apis: ['setTimeout', 'Date'], now: 1000 * day });
  const notes = new Map<string, string>();
  let asked = 0;
  const storage = { persisted: async () => false, persist: async () => (asked++, false) };
  await saveOnNewPage(storage, notes);
  await saveOnNewPage(storage, notes);
  assert.equal(asked, 1);
  mock.timers.tick(31 * day);
  await saveOnNewPage(storage, notes);
  assert.equal(asked, 2);
});

test('nothing is asked when storage is already persistent, and failures stay quiet', async () => {
  mock.timers.enable({ apis: ['setTimeout', 'Date'], now: 1000 * day });
  const refuse = async () => assert.fail('must not ask');
  await saveOnNewPage({ persisted: async () => true, persist: refuse }, new Map());
  const broken = async () => Promise.reject(new Error('blocked'));
  await saveOnNewPage({ persisted: broken, persist: refuse }, new Map());
  await saveOnNewPage({}, new Map());
});
