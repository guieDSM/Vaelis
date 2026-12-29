import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

let onMessage;
let onEvent;
let onDetach;
let sent;
let failFetch = false;
let responseStatus = 204;
let fetchCount = 0;
const commands = [];
const session = new Map();
const chrome = {
  runtime: {onMessage: {addListener(fn) { onMessage = fn; }}},
  storage: {session: {
    async get(key) { return {[key]: session.get(key)}; },
    async set(values) { for (const [key, value] of Object.entries(values)) session.set(key, value); },
    async remove(key) { session.delete(key); }
  }},
  tabs: {
    async query() { return [{id: 7, url: 'https://site.example.test/episodes/example/'}]; },
    async reload() {}
  },
  action: {
    async setBadgeText() {},
    async setBadgeBackgroundColor() {}
  },
  debugger: {
    onEvent: {addListener(fn) { onEvent = fn; }},
    onDetach: {addListener(fn) { onDetach = fn; }},
    async attach() {},
    async detach(source) { onDetach(source); },
    async sendCommand(source, method) {
      commands.push({source, method});
      if (method === 'Network.getResponseBody') {
        return {body: source.sessionId
          ? '<html><title>404 Not Found</title><h1>404 Not Found</h1></html>'
          : '<html><title>Episode</title></html>', base64Encoded: false};
      }
      return {};
    }
  }
};
const context = {chrome, AbortSignal, URL, atob, setTimeout, clearTimeout,
  fetch: async (_url, request) => {
    assert.equal(_url, 'http://127.0.0.1:18472/capture');
    assert.equal(request.redirect, 'error');
    assert.equal(request.credentials, 'omit');
    assert.equal(request.headers['X-Throne-Capture'], '1');
    assert(request.signal instanceof AbortSignal);
    fetchCount++;
    if (failFetch) throw new Error('bridge unavailable');
    sent = JSON.parse(request.body);
    return {ok: true, status: responseStatus};
  }};
vm.runInNewContext(fs.readFileSync(new URL('./background.js', import.meta.url), 'utf8'), {...context});

function message(command) {
  return new Promise(resolve => onMessage({command}, {}, resolve));
}

assert.equal((await message('invalid')).errorCode, 'unknownCommand');
assert.equal((await message('stop')).errorCode, 'notActive');
assert.equal((await message('send')).errorCode, 'noCapture');
const query = chrome.tabs.query;
chrome.tabs.query = async () => [{id: 7, url: 'chrome://extensions'}];
assert.equal((await message('start')).errorCode, 'invalidTab');
chrome.tabs.query = query;
chrome.debugger.attach = async () => { throw new Error('private debugger details'); };
assert.equal((await message('start')).errorCode, 'attachFailed');
chrome.debugger.attach = async () => {};
assert.equal((await message('start')).active, true);
onEvent({tabId: 7}, 'Target.attachedToTarget', {sessionId: 'iframe-1'});
await new Promise(resolve => setImmediate(resolve));
assert(commands.some(x => x.source.sessionId === 'iframe-1' && x.method === 'Network.enable'));

const unrelated = {tabId: 8};
onEvent(unrelated, 'Network.requestWillBeSent', {requestId: 'wrong', request: {url: 'https://unrelated.example.test/'}});
onEvent(unrelated, 'Network.responseReceived', {requestId: 'wrong', type: 'Document',
  response: {url: 'https://unrelated.example.test/', status: 404, mimeType: 'text/html'}});

const frame = {tabId: 7, sessionId: 'iframe-1'};
onEvent(frame, 'Network.requestWillBeSent', {requestId: 'player',
  request: {url: 'https://player.example.test/embed/example'}});
onEvent(frame, 'Network.responseReceived', {requestId: 'player', type: 'Document',
  response: {url: 'https://player.example.test/embed/example', status: 200, mimeType: 'text/html'}});
onEvent(frame, 'Network.requestWillBeSent', {requestId: 'one', request: {url: 'https://cdn.example.test/player?id=private'}});
onEvent(frame, 'Network.responseReceived', {requestId: 'one', type: 'Document',
  response: {url: 'https://cdn.example.test/player?id=private', status: 200, mimeType: 'text/html'}});
onEvent(frame, 'Network.loadingFinished', {requestId: 'one', encodedDataLength: 545});

onEvent({tabId: 7}, 'Network.requestWillBeSent', {requestId: 'ad', request: {url: 'https://ads.example.test/ad.js'}});
onEvent({tabId: 7}, 'Network.loadingFailed', {requestId: 'ad', errorText: 'net::ERR_BLOCKED_BY_CLIENT'});
await new Promise(resolve => setImmediate(resolve));

onEvent(frame, 'Network.requestWillBeSent', {requestId: 'again',
  request: {url: 'https://PLAYER.example.test./duplicate'}});
onEvent(frame, 'Network.responseReceived', {requestId: 'issue',
  response: {url: 'https://CDN.example.test./a', status: 503}});
onEvent(frame, 'Network.responseReceived', {requestId: 'issue2',
  response: {url: 'https://cdn.example.test/b', status: 503}});
const live = await message('status');
assert.equal(live.snapshot.hosts.find(h => h.host === 'player.example.test').requests, 2);
assert.equal(live.active, true);
assert(live.snapshot.hosts.some(item => item.host === 'cdn.example.test'));
assert(live.snapshot.hosts.some(item => item.host === 'ads.example.test'
  && item.issues.includes('browser_blocked')));
assert(!live.snapshot.hosts.some(item => item.host === 'unrelated.example.test'));
assert.deepEqual(JSON.parse(JSON.stringify(live.snapshot.events)),
  [{host: 'cdn.example.test', reason: 'html_error'}, {host: 'cdn.example.test', reason: 'http_error'}]);

assert.equal((await message('stop')).active, false);
assert.equal(sent.site, 'site.example.test');
assert.deepEqual(JSON.parse(JSON.stringify(sent.events)), [{host: 'cdn.example.test', reason: 'html_error'}, {host: 'cdn.example.test', reason: 'http_error'}]);
assert.equal(sent.blocked, 1);
assert.deepEqual(sent.observed, ['player.example.test']);
assert(!('hosts' in sent));
assert(!JSON.stringify(sent).includes('private'));
assert.equal((await message('status')).snapshot.delivered, true);
vm.runInNewContext(fs.readFileSync(new URL('./background.js', import.meta.url), 'utf8'), context);
assert.equal((await message('status')).snapshot.delivered, true);
assert((await message('status')).snapshot.hosts.some(item => item.host === 'cdn.example.test'));
failFetch = true;
assert.equal((await message('send')).errorCode, 'deliveryFailed');
assert.equal((await message('status')).snapshot.delivered, false);
failFetch = false;
assert.equal((await message('send')).snapshot.delivered, true);
responseStatus = 200;
assert.equal((await message('send')).errorCode, 'deliveryFailed');
assert.equal(fetchCount, 4);
responseStatus = 204;
await message('start');
for (const url of ['file:///private', 'http://0.0.0.0/', 'https://bad-.test/', 'http://[::]/']) {
  onEvent(frame, 'Network.requestWillBeSent', {requestId: url, request: {url}});
}
for (let i = 0; i < 510; i++) {
  onEvent(frame, 'Network.responseReceived', {requestId: String(i),
    response: {url: `https://host${i}.example.test/private`, status: i < 110 ? 404 : 200}});
}
onDetach({tabId: 7});
const interrupted = (await message('status')).snapshot;
assert(interrupted.interrupted);
assert.equal(interrupted.hosts.length, 500);
assert.equal(interrupted.hostOverflow, 10);
assert.equal(interrupted.events.length, 100);
assert.equal(interrupted.eventOverflow, 10);
assert.equal(interrupted.observed.length, 100);
assert(!JSON.stringify(interrupted).includes('private'));
const retry = message('send');
assert.equal((await message('status')).pendingCommand, 'send');
assert.equal((await retry).snapshot.delivered, true);
assert.equal(fetchCount, 5);
console.log('capture test passed');
