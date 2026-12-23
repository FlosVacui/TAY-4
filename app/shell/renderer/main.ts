// Точка входа окна: соединяет ui, сеанс через мост и ядро через порт.
import { mount } from 'svelte';
import type { FromCore, PortLike, Problem, ToCore } from '../../contract';
import { CoreClient, WasmCore, problem } from '../../contract';
import wasmUrl from '../../contract/tay4.wasm?url';
import type { CommandReply, SessionClient, Snapshot } from '../../session';
import App from '../../ui/App.svelte';
import { AppView, provideView } from '../../view';
import type { Bridge } from '../bridge';
import type { CoreNews } from '../bridge';
import { CHANNELS } from '../bridge';
import { Latest } from './latest';

declare global {
  interface Window {
    tay4: Bridge;
  }
}

/** Сеанс живёт в главном процессе: сюда приходят снимки. */
class BridgeClient implements SessionClient {
  snapshot: Snapshot;
  readonly #listeners = new Set<(snapshot: Snapshot) => void>();

  constructor(first: Snapshot, news: Latest<Snapshot>) {
    this.snapshot = first;
    news.offer(first);
    news.listen((snapshot) => {
      this.snapshot = snapshot;
      for (const run of [...this.#listeners]) run(snapshot);
    });
  }

  subscribe(run: (snapshot: Snapshot) => void): () => void {
    this.#listeners.add(run);
    run(this.snapshot);
    return () => void this.#listeners.delete(run);
  }

  send: SessionClient['send'] = (command): Promise<CommandReply> => window.tay4.send(command);
}

const wrap = (port: MessagePort): PortLike<ToCore, FromCore> => ({
  post: (message) => port.postMessage(message),
  listen(receive) {
    port.onmessage = (event: MessageEvent<FromCore>) => receive(event.data);
  },
  onClose: (run) => port.addEventListener('close', run),
  close: () => port.close(),
});

let view: AppView | null = null;
/** Уведомления, которые пришли раньше вида. */
const early: Problem[] = [];
let faults = 0;
/** Непойманное исключение: журнал и MSG-067; до открытия вида окно закрывает главный процесс. */
function fault(error: unknown): void {
  faults += 1;
  // Ошибка в кадре рисования повторялась бы без конца
  if (faults > 20) return;
  window.tay4.fault({ name: error instanceof Error ? error.name : 'unknown', fatal: view === null });
  view?.notify(problem('MSG-067'), 'error');
}
window.addEventListener('error', (event) => {
  // Без исключения приходят только предупреждения браузера
  if (event.error) fault(event.error);
});
window.addEventListener('unhandledrejection', (event) => fault(event.reason));

const client = new CoreClient();
// Подписки — до запроса: ядро может стать готовым, пока собирается WASM
const snapshots = new Latest<Snapshot>((snapshot) => snapshot.version);
const news = new Latest<CoreNews>(({ n }) => n);
window.tay4.onSnapshot(snapshots.offer);
window.tay4.onCore(news.offer);
window.tay4.onNotice((reason) => {
  if (view) view.notify(reason, 'error');
  else early.push(reason);
});
// Порт может прийти раньше, чем готов вид: задачи подождут в CoreClient
window.addEventListener('message', (event) => {
  const [port] = event.ports;
  if (event.source === window && event.data === CHANNELS.port && port) client.connect(wrap(port));
});

async function start(): Promise<void> {
  const [hello, wasm] = await Promise.all([
    window.tay4.hello(),
    WebAssembly.compileStreaming(fetch(wasmUrl)),
  ]);
  const opened = new AppView({
    session: new BridgeClient(hello.snapshot, snapshots),
    core: new WasmCore(wasm),
    client,
    clock: {
      now: () => performance.now(),
      setTimeout: (run, ms) => window.setTimeout(run, ms),
      clearTimeout: (timer) => window.clearTimeout(timer as number | undefined),
    },
    mac: hello.mac,
    version: hello.version,
    careful: hello.careful,
  });
  news.offer(hello.core);
  news.listen(({ state }) => {
    if (state.t === 'lost') {
      // MSG-063 «остановился» — его уже поднимают; прочее — до «Перезапустить расчёт»
      const { msg, reason } = state.problem;
      client.lose(state.problem, msg !== 'MSG-063' || reason !== 'coreStopped');
    }
    opened.setCore(state);
  });
  if (hello.reopened) opened.notify(problem('MSG-069'));
  provideView(opened);
  mount(App, { target: document.getElementById('app') as HTMLElement });
  view = opened;
  for (const reason of early.splice(0)) view.notify(reason, 'error');
}

void start().catch(fault);
