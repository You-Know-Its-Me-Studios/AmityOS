// The client of amityd's local socket (decision 0006; crates/amityd/src/wire.rs): one JSON
// object a line each way, version 1. Used by the extension and by its tests.
'use strict';

const net = require('net');
const path = require('path');

const VERSION = 1;

/** The socket of the session's amityd: `$XDG_RUNTIME_DIR/amityd.sock`, or the setting. */
function socketPath(configured, environment = process.env) {
  if (configured) {
    return configured;
  }
  const runtime = environment.XDG_RUNTIME_DIR;
  return runtime && path.isAbsolute(runtime) ? path.join(runtime, 'amityd.sock') : null;
}

/**
 * Asks amityd one question ({op: 'status'}, {op: 'ask', request}, {op: 'explain', target,
 * folder}) and resolves with its answer ({ok, status, reply, error, message}). Rejects when
 * the socket cannot be reached or the answer is not understood.
 */
function call(socket, question, timeoutMs = 180000) {
  return new Promise((resolve, reject) => {
    const connection = net.createConnection(socket);
    let received = '';
    let settled = false;
    const finish = (error, value) => {
      if (settled) {
        return;
      }
      settled = true;
      connection.destroy();
      if (error) {
        reject(error);
      } else {
        resolve(value);
      }
    };
    connection.setTimeout(timeoutMs, () => finish(new Error('amityd did not answer in time')));
    connection.on('error', (error) => finish(error));
    connection.on('connect', () => {
      connection.write(JSON.stringify(Object.assign({ v: VERSION }, question)) + '\n');
    });
    connection.on('data', (chunk) => {
      received += chunk.toString('utf8');
      const end = received.indexOf('\n');
      if (end < 0) {
        return;
      }
      try {
        const answer = JSON.parse(received.slice(0, end));
        if (answer.v !== VERSION) {
          finish(new Error(`amityd speaks version ${answer.v}, not ${VERSION}`));
        } else {
          finish(null, answer);
        }
      } catch (error) {
        finish(new Error(`amityd's answer is not understood: ${error.message}`));
      }
    });
    connection.on('end', () => finish(new Error('amityd hung up without an answer')));
  });
}

/** A request as amityd takes it (amityd::Request). */
function request(text, { folder = null, attachment = null, tools = [] } = {}) {
  return { text, workspace: null, folder, attachment, tools };
}

/** The words of an answer: the reply's text, or why there is none. */
function words(answer) {
  if (answer.ok && answer.reply) {
    return answer.reply.text;
  }
  return answer.message || 'Amity did not answer.';
}

/** "Amity · connected" for a status. */
function statusWords(answer) {
  if (!answer.ok || !answer.status) {
    return 'Amity · not running';
  }
  const link = { connected: 'connected', offline: 'offline', signed_out: 'signed out' }[answer.status.link] || answer.status.link;
  const source = answer.status.source === 'stand_in' ? 'stand-in' : 'cloud';
  return `Amity · ${source} · ${link}`;
}

module.exports = { VERSION, socketPath, call, request, words, statusWords };
