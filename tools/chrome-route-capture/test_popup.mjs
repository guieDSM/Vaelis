import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const asset = path => new URL(path, import.meta.url);
const read = path => fs.readFileSync(asset(path), 'utf8');
const manifest = JSON.parse(read('manifest.json'));
assert.equal(manifest.manifest_version, 3);
assert.equal(manifest.version, '0.3.6');
assert.equal(manifest.default_locale, 'ru');
assert.deepEqual(manifest.host_permissions, ['http://127.0.0.1:18472/*']);
assert.deepEqual(manifest.permissions, ['debugger', 'tabs', 'activeTab', 'storage']);
assert.doesNotMatch(read('manifest.json').replace(manifest.host_permissions[0], ''), /:\/\//);
assert.equal(manifest.background.service_worker, 'background.js');
assert.equal(manifest.action.default_popup, 'popup.html');
assert.deepEqual(manifest.action.default_icon, manifest.icons);
assert.deepEqual(Object.keys(manifest.icons), ['16', '32', '48', '128']);
for (const [size, file] of Object.entries(manifest.icons)) {
  assert.equal(file, size === '128' ? 'icon.png' : 'icon' + size + '.png');
  const png = fs.readFileSync(asset(file));
  assert.equal(png.toString('ascii', 1, 4), 'PNG');
  assert.equal(png.readUInt32BE(16), Number(size));
  assert.equal(png.readUInt32BE(20), Number(size));
}

const html = read(manifest.action.default_popup);
const css = read('popup.css');
const js = read('popup.js');
const worker = read(manifest.background.service_worker);
assert.deepEqual([...html.matchAll(/(?:src|href)="([^"]+)"/g)].map(m => m[1]).sort(),
  ['icon.png', 'popup.css', 'popup.js']);
assert.equal((html.match(/<script\b/gi) || []).length, 1);
assert.match(html, /<script src="popup\.js" defer><\/script>/);
assert.doesNotMatch(html, /<style\b|\s(?:style|on\w+)\s*=|javascript:|:\/\//i);
assert.doesNotMatch(css, /@import|url\s*\(/i);
assert.match(css, /prefers-reduced-motion/);
assert.match(css, /overflow-wrap:\s*anywhere/);
assert.match(html, /role="status" aria-live="polite"/);
assert.doesNotMatch(js + worker.replace('http://127.0.0.1:18472/capture', ''), /:\/\//);
assert.doesNotMatch(js, /innerHTML|outerHTML|insertAdjacentHTML|eval\(|\.message\.includes/);
const [ru, en] = ['ru', 'en'].map(lang => JSON.parse(read('_locales/' + lang + '/messages.json')));
assert.deepEqual(Object.keys(ru).sort(), Object.keys(en).sort());
for (const lang of [ru, en]) {
  for (const {message} of Object.values(lang)) assert(message.trim());
  for (const [, key] of read('manifest.json').matchAll(/__MSG_(\w+)__/g)) assert(lang[key]);
}

class Element {
  children = [];
  listeners = {};
  value = '';
  content = '';
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.children = children; }
  addEventListener(name, fn) { this.listeners[name] = fn; }
  setAttribute(name, value) { this[name] = value; }
  set textContent(value) { this.content = String(value); this.children = []; }
  get textContent() { return this.content + this.children.map(child => child.textContent).join(''); }
  set innerHTML(_) { assert.fail('Unsafe HTML write'); }
}
const tick = () => new Promise(resolve => setImmediate(resolve));
async function popup(locale, initial = {active: false, snapshot: null}) {
  const elements = Object.fromEntries([...html.matchAll(/\bid="([^"]+)"/g)].map(m => [m[1], new Element()]));
  const document = {documentElement: {}, getElementById: id => elements[id],
    createElement: () => new Element(), createDocumentFragment: () => new Element()};
  const requests = [];
  const replies = [initial];
  const chrome = {runtime: {async sendMessage({command}) {
    requests.push(command);
    return replies.shift();
  }}};
  if (locale) chrome.i18n = {getUILanguage: () => locale, getMessage(key) {
    const entry = (locale === 'en' ? en : ru)[key];
    assert(entry, 'Missing message ' + key);
    return entry.message;
  }};
  let poll;
  const context = vm.createContext({document, chrome, setInterval(fn) { poll = fn; }});
  vm.runInContext(js, context);
  await tick();
  for (const [key, text] of Object.entries(vm.runInContext('fallback', context))) {
    assert.equal(text, ru[key].message);
  }
  return {elements, requests, replies, poll, click: elements.primary.listeners.click};
}

const hostile = '<img src=x onerror=alert(1)>';
const snapshot = {site: hostile, hosts: [{host: hostile, requests: 2, issues: ['http_error'], types: ['Document']}],
  events: [{host: hostile, reason: 'http_error'}], observed: ['cdn.example.test'], blocked: 1,
  hostOverflow: 2, eventOverflow: 3};
const {elements: ui, requests, replies, poll, click} = await popup();
assert.equal(ui.label.textContent, 'Начать захват');
assert.equal(ui.status.textContent, ru.firstStep.message);
replies.push({active: true, snapshot});
await click();
assert.equal(ui.label.textContent, 'Завершить и передать');
assert(ui.hosts.textContent.includes(hostile));
assert.equal(ui['host-count'].textContent, '1+');
assert.match(ui['payload-meta'].textContent, /лимита: 3/);
ui.filter.value = 'missing';
ui.filter.listeners.input();
assert.equal(ui.hosts.textContent, ru.noMatches.message);
ui.filter.value = 'IMG';
ui.filter.listeners.input();
assert(ui.hosts.textContent.includes(hostile));
ui.payload.open = true;
ui.payload.listeners.toggle();
assert(ui.events.textContent.includes(hostile));
assert(ui.events.textContent.includes('cdn.example.test'));

function deferred() {
  let resolve;
  const promise = new Promise(done => { resolve = done; });
  return {promise, resolve};
}
const stale = deferred();
const delivery = deferred();
replies.push(stale.promise, delivery.promise);
poll();
const stopping = click();
await click();
assert.equal(ui.label.textContent, 'Отправка…');
assert(ui.primary.disabled);
delivery.resolve({active: false, snapshot, errorCode: 'deliveryFailed'});
await stopping;
stale.resolve({active: true, snapshot});
await tick();
assert.equal(ui.label.textContent, 'Повторить передачу');
assert.equal(ui.status.textContent, ru.deliveryFailed.message);
replies.push({active: false, snapshot: {...snapshot, delivered: true}});
await click();
assert.equal(ui.label.textContent, 'Начать новый захват');
assert.equal(ui.delivery.textContent, ru.sent.message);
assert.deepEqual(requests, ['status', 'start', 'status', 'stop', 'send']);

const interrupted = await popup('en', {active: false, snapshot: {...snapshot, interrupted: true}});
assert.equal(interrupted.elements.label.textContent, en.retry.message);
assert.equal(interrupted.elements.status.textContent, en.interruptedHint.message);
assert.equal(interrupted.elements.restart.hidden, false);
const pending = await popup('ru', {active: false, snapshot, pendingCommand: 'send'});
assert(pending.elements.primary.disabled);
pending.replies.push({active: false, snapshot: {...snapshot, delivered: true}});
pending.poll();
await tick();
assert.equal(pending.elements.label.textContent, ru.restart.message);
for (const code of ['invalidTab', 'attachFailed', 'notActive', 'noCapture', 'unknownCommand', 'workerError', 'deliveryFailed']) {
  assert(worker.includes("'" + code + "'"));
  const app = await popup('en');
  app.replies.push({active: false, errorCode: code, message: 'untrusted text'});
  await app.click();
  assert.equal(app.elements.status.textContent, en[code].message);
  assert.equal(app.elements.status.className, 'error');
}
console.log('popup test passed');
