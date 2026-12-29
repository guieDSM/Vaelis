// Keep a local fallback for previewing popup.html outside the extension.
const fallback = {
  "title": "Проверка вкладки",
  "ready": "Готово",
  "capturing": "Идёт захват",
  "sending": "Отправка…",
  "sendingHint": "Передаём домены и результаты запросов в Vaelis.",
  "starting": "Запуск…",
  "sent": "Передано",
  "failed": "Не передано",
  "interrupted": "Прервано",
  "error": "Ошибка",
  "start": "Начать захват",
  "stop": "Завершить и передать",
  "restart": "Начать новый захват",
  "retry": "Повторить передачу",
  "firstStep": "Сначала включите приём доменов в Vaelis. При запуске захвата вкладка перезагрузится.",
  "activeHint": "Воспроизведите проблему на сайте, затем завершите захват.",
  "sentHint": "Проверьте полученные домены в Vaelis и выберите нужные.",
  "interruptedHint": "Захват прерван. Собранные домены сохранены. Включите приём в Vaelis и повторите передачу.",
  "deliveryFailed": "Vaelis не принял данные. Включите приём доменов для этого сайта в Vaelis и повторите передачу.",
  "invalidTab": "Откройте страницу HTTP или HTTPS и повторите захват.",
  "attachFailed": "Не удалось подключиться к вкладке. Закройте DevTools и повторите захват.",
  "notActive": "Захват уже завершён.",
  "noCapture": "Нет данных для передачи. Начните захват.",
  "unknownCommand": "Команда не поддерживается. Обновите расширение.",
  "workerError": "Не удалось получить состояние захвата. Откройте расширение ещё раз.",
  "domains": "Домены вкладки",
  "filter": "Найти домен",
  "empty": "Здесь появятся домены, к которым обращается вкладка.",
  "noRequests": "Запросов пока нет.",
  "noMatches": "Подходящих доменов нет.",
  "hostLimit": "Запросов сверх лимита",
  "requests": "запр.",
  "mainSite": "основной сайт",
  "delivery": "Передача в Vaelis",
  "none": "Нет данных",
  "collecting": "Сбор данных",
  "summary": "Домен сайта, ошибки запросов и до 100 других доменов.",
  "errors": "Ошибок",
  "observed": "Других доменов",
  "blocked": "Блокировок браузером",
  "eventLimit": "Ошибок сверх лимита",
  "details": "Состав передачи",
  "observedHost": "Без сетевой ошибки",
  "privacy": "Полные ссылки, cookies и содержимое страниц не передаются.",
  "html_error": "Страница ошибки",
  "http_error": "HTTP-ошибка",
  "network_error": "Ошибка соединения",
  "browser_blocked": "Блокировка браузером",
  "Document": "страница",
  "Script": "скрипт",
  "Media": "видео или аудио",
  "XHR": "запрос",
  "Fetch": "запрос",
  "Image": "изображение",
  "Stylesheet": "стиль",
  "Font": "шрифт",
  "other": "другое"
};
const api = globalThis.chrome;
const byId = id => document.getElementById(id);
const messages = new Map();
function t(key) {
  if (!messages.has(key)) messages.set(key, api?.i18n?.getMessage(key) || fallback[key]);
  return messages.get(key);
}
const primary = byId('primary');
const restart = byId('restart');
const filter = byId('filter');
const hosts = byId('hosts');
const payload = byId('payload');
const statusLine = byId('status');

document.documentElement.lang = api?.i18n?.getUILanguage?.().startsWith('en') ? 'en' : 'ru';
document.title = 'Vaelis — ' + t('title');
byId('subtitle').textContent = t('title');
byId('domains').textContent = t('domains');
byId('send-title').textContent = t('delivery');
byId('details').textContent = t('details');
byId('privacy').textContent = t('privacy');
restart.textContent = t('restart');
filter.placeholder = t('filter');
filter.setAttribute('aria-label', t('filter'));

let current = {active: false, snapshot: null};
let busy = null;
let polling = false;
let revision = 0;

function row(host, caption, requests, issue = false) {
  const item = document.createElement('div');
  item.className = 'row';
  const info = document.createElement('div');
  const name = document.createElement('div');
  name.className = 'host';
  name.textContent = host;
  info.append(name);
  if (caption) {
    const meta = document.createElement('div');
    meta.className = issue ? 'meta issue' : 'meta';
    meta.textContent = caption;
    info.append(meta);
  }
  item.append(info);
  if (requests != null) {
    const count = document.createElement('span');
    count.className = 'count';
    count.textContent = requests + ' ' + t('requests');
    item.append(count);
  }
  return item;
}

function renderHosts() {
  const snapshot = current.snapshot;
  const items = snapshot?.hosts || [];
  const overflow = snapshot?.hostOverflow || 0;
  byId('host-count').textContent = items.length + (overflow ? '+' : '');
  byId('host-overflow').hidden = !overflow;
  byId('host-overflow').textContent = overflow ? t('hostLimit') + ': ' + overflow : '';
  const query = filter.value.trim().toLowerCase();
  const matches = items.filter(item => item.host.includes(query));
  const fragment = document.createDocumentFragment();
  if (!matches.length) {
    const empty = document.createElement('div');
    empty.className = 'empty';
    empty.textContent = t(items.length ? 'noMatches' : snapshot ? 'noRequests' : 'empty');
    fragment.append(empty);
  }
  for (const item of matches) {
    const types = (item.types || []).map(type =>
      t(['Document', 'Script', 'Media', 'XHR', 'Fetch', 'Image', 'Stylesheet', 'Font'].includes(type) ? type : 'other'));
    const issues = (item.issues || []).map(t);
    const meta = [item.host === snapshot.site ? t('mainSite') : '', ...new Set(types), ...issues];
    fragment.append(row(item.host, meta.filter(Boolean).join(' · '), item.requests, issues.length > 0));
  }
  hosts.replaceChildren(fragment);
}

function renderDetails() {
  const snapshot = current.snapshot;
  const events = byId('events');
  if (!snapshot || !payload.open) {
    events.replaceChildren();
    return;
  }
  const fragment = document.createDocumentFragment();
  fragment.append(row(snapshot.site, t('mainSite')));
  for (const event of snapshot.events) fragment.append(row(event.host, t(event.reason), null, true));
  for (const host of snapshot.observed || []) fragment.append(row(host, t('observedHost')));
  events.replaceChildren(fragment);
}

function render() {
  const {active, snapshot, errorCode, pendingCommand} = current;
  const pending = busy || pendingCommand;
  const sending = pending === 'stop' || pending === 'send';
  const retry = !active && snapshot && !snapshot.delivered;
  const sent = snapshot?.delivered;
  const state = sending ? 'sending' : pending ? 'starting' : active ? 'capturing'
    : sent ? 'sent' : snapshot?.interrupted ? 'interrupted' : retry ? 'failed' : 'ready';
  const error = !pending && errorCode;
  const hint = error || (active ? 'activeHint' : sent ? 'sentHint'
    : snapshot?.interrupted ? 'interruptedHint' : retry ? 'deliveryFailed' : 'firstStep');
  const text = t(sending ? 'sendingHint' : pending ? 'firstStep' : hint) || t('workerError');
  if (statusLine.textContent !== text) statusLine.textContent = text;
  statusLine.className = !pending && (error || retry) ? 'error' : '';
  const pill = byId('pill');
  pill.textContent = t(error && !retry ? 'error' : state);
  pill.className = statusLine.className || (active || sent ? 'success' : '');
  primary.disabled = Boolean(pending);
  primary.className = pending ? 'busy' : active ? 'send' : retry ? 'retry' : 'record';
  byId('label').textContent = t(pending ? state : active ? 'stop' : retry ? 'retry' : sent ? 'restart' : 'start');
  restart.hidden = !retry || Boolean(pending);

  const delivery = byId('delivery');
  delivery.textContent = t(sending ? 'sending' : active ? 'collecting' : sent ? 'sent' : retry ? 'failed' : 'none');
  delivery.className = sending ? '' : sent ? 'success' : retry ? 'error' : '';
  const meta = snapshot ? [
    t('errors') + ': ' + snapshot.events.length,
    t('observed') + ': ' + (snapshot.observed?.length || 0),
    t('blocked') + ': ' + snapshot.blocked
  ] : [t('summary')];
  if (snapshot?.eventOverflow) meta.push(t('eventLimit') + ': ' + snapshot.eventOverflow);
  byId('payload-meta').textContent = meta.join(' · ');
  payload.hidden = !snapshot;
  renderDetails();
  renderHosts();
}

async function requestState(command) {
  const result = await api.runtime.sendMessage({command});
  if (typeof result?.active !== 'boolean') throw new Error('Missing capture state');
  return result;
}

async function refresh() {
  if (busy || polling) return;
  const request = revision;
  polling = true;
  try {
    const result = await requestState('status');
    if (request === revision) current = result;
  } catch {
    if (request === revision) current.errorCode = 'workerError';
  } finally {
    polling = false;
    if (request === revision) render();
  }
}

async function call(command) {
  if (busy || current.pendingCommand) return;
  revision++;
  busy = command;
  render();
  try {
    current = await requestState(command);
    if (command === 'start' && current.active) {
      filter.value = '';
      payload.open = false;
    }
  } catch {
    current.errorCode = 'workerError';
  } finally {
    busy = null;
    render();
  }
}

primary.addEventListener('click', () => {
  const retry = current.snapshot && !current.snapshot.delivered;
  return call(current.active ? 'stop' : retry ? 'send' : 'start');
});
restart.addEventListener('click', () => call('start'));
filter.addEventListener('input', renderHosts);
payload.addEventListener('toggle', renderDetails);
if (api?.runtime?.sendMessage) {
  refresh();
  setInterval(() => {
    if (current.active || current.pendingCommand || current.errorCode === 'workerError') refresh();
  }, 1000);
} else {
  render();
  primary.disabled = true;
}
