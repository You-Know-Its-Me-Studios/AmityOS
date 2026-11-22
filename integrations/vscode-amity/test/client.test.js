// The extension's client against a server that answers as amityd's socket does
// (crates/amityd/src/wire.rs). Run with `node --test test`.
'use strict';

const test = require('node:test');
const assert = require('node:assert');
const net = require('node:net');
const os = require('node:os');
const path = require('node:path');
const amityd = require('../lib/amityd');

function address(name) {
  return process.platform === 'win32'
    ? `\\\\.\\pipe\\amity-test-${process.pid}-${name}`
    : path.join(os.tmpdir(), `amity-test-${process.pid}-${name}.sock`);
}

/** A server that answers each line with `respond(question)`, and keeps what it was asked. */
function server(name, respond) {
  const asked = [];
  const where = address(name);
  const listener = net.createServer((connection) => {
    let received = '';
    connection.on('data', (chunk) => {
      received += chunk.toString('utf8');
      let end;
      while ((end = received.indexOf('\n')) >= 0) {
        const question = JSON.parse(received.slice(0, end));
        received = received.slice(end + 1);
        asked.push(question);
        const answer = respond(question);
        if (answer !== undefined) {
          connection.write(typeof answer === 'string' ? answer : JSON.stringify(answer) + '\n');
        }
      }
    });
  });
  return new Promise((resolve) => listener.listen(where, () => resolve({ where, asked, close: () => listener.close() })));
}

test('the socket is in the runtime folder, or the setting', () => {
  assert.strictEqual(amityd.socketPath('', { XDG_RUNTIME_DIR: '/run/user/1000' }), path.join('/run/user/1000', 'amityd.sock'));
  assert.strictEqual(amityd.socketPath('/elsewhere.sock', {}), '/elsewhere.sock');
  assert.strictEqual(amityd.socketPath('', {}), null);
});

test('a question goes as one versioned line and the answer comes back', async () => {
  const fake = await server('ask', (question) => ({ v: 1, ok: true, reply: { source: 'stand_in', text: `You asked: ${question.request.text}`, proposals: [] } }));
  const answer = await amityd.call(fake.where, { op: 'ask', request: amityd.request('why?', { folder: '/w', attachment: '/w/a.ts' }) });
  assert.deepStrictEqual(fake.asked[0], { v: 1, op: 'ask', request: { text: 'why?', workspace: null, folder: '/w', attachment: '/w/a.ts', tools: [] } });
  assert.strictEqual(amityd.words(answer), 'You asked: why?');
  fake.close();
});

test('a refusal says why; the status reads as words', async () => {
  const fake = await server('refused', (question) =>
    question.op === 'status'
      ? { v: 1, ok: true, status: { source: 'stand_in', link: 'offline', account: null, model: null, response_time: null, usage: null } }
      : { v: 1, ok: false, error: 'offline', message: 'Amity Cloud cannot be reached.' });
  assert.strictEqual(amityd.words(await amityd.call(fake.where, { op: 'explain', target: { text: 'error' } })), 'Amity Cloud cannot be reached.');
  assert.strictEqual(amityd.statusWords(await amityd.call(fake.where, { op: 'status' })), 'Amity · stand-in · offline');
  fake.close();
});

test('another version, nonsense, no answer and no daemon are errors', async () => {
  const other = await server('version', () => ({ v: 2, ok: true }));
  await assert.rejects(amityd.call(other.where, { op: 'status' }), /version 2/);
  other.close();
  const nonsense = await server('nonsense', () => 'not json\n');
  await assert.rejects(amityd.call(nonsense.where, { op: 'status' }), /not understood/);
  nonsense.close();
  const silent = await server('silent', () => undefined);
  await assert.rejects(amityd.call(silent.where, { op: 'status' }, 300), /in time/);
  silent.close();
  await assert.rejects(amityd.call(address('nobody'), { op: 'status' }));
});
