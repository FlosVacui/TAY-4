// Точка входа окна: соединяет ui, сеанс через мост и ядро через порт.
import { mount } from 'svelte';
import type { PortLike, ToCore, ToWindow } from '../../contract';
import { CoreClient, WasmCore, problem } from '../../contract';
import wasmUrl from '../../contract/tay4.wasm?url';
import type { CommandReply, ExportFile, FileLists, SessionClient, Snapshot } from '../../session';
import App from '../../ui/App.svelte';
import type { CommandId } from '../../view';
import { AppView, provideView } from '../../view';
import type { Bridge } from '../bridge';
import type { CoreNews, Hush, Notice, Question, Shown } from '../bridge';
import { CHANNELS } from '../bridge';
import { follow } from './core-news';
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

const wrap = (port: MessagePort): PortLike<ToCore, ToWindow> => ({
  post: (message) => port.postMessage(message),
  listen(receive) {
    port.onmessage = (event: MessageEvent<ToWindow>) => receive(event.data);
  },
  onClose: (run) => port.addEventListener('close', run),
  close: () => port.close(),
});

let view: AppView | null = null;
/** Уведомления и вопросы, которые пришли раньше вида. */
const early: ((ready: AppView) => void)[] = [];
/** Выполнить сейчас или когда вид откроется. */
const later = (run: (ready: AppView) => void): void => {
  if (view) run(view);
  else early.push(run);
};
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
window.tay4.onLists((lists: FileLists) => later((ready) => ready.setLists(lists)));
window.tay4.onNotice((notice: Notice | Hush | Shown) =>
  later((ready) => {
    if ('hush' in notice) ready.hush(notice.hush);
    else if ('example' in notice) ready.showExample(notice.example);
    else ready.notify(notice.problem, notice.kind, notice.actions, notice.topic);
  }),
);
window.tay4.onAsk(({ id, problem: reason, buttons }: Question) =>
  later((ready) => {
    const answer = (button: string | null) => void window.tay4.send({ t: 'shell.answer', id, button });
    ready.ask(reason, Object.fromEntries(buttons.map((key) => [key, () => answer(key)])), () => answer(null));
  }),
);
// Порт может прийти раньше, чем готов вид: задачи подождут в CoreClient
window.addEventListener('message', (event) => {
  const [port] = event.ports;
  if (event.source === window && event.data === CHANNELS.port && port) client.connect(wrap(port));
});

/** Файл, брошенный в окно, открывается (FR-FIL-010). Остальное, что тащат, — не наше. */
function takeDrops(opened: AppView): void {
  const files = (event: DragEvent) => event.dataTransfer?.types.includes('Files') ?? false;
  window.addEventListener('dragover', (event) => {
    if (!files(event) || !event.dataTransfer) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'copy';
    opened.setDropping(true);
  });
  window.addEventListener('dragleave', (event) => {
    // Ушли с окна, а не с одного элемента на другой
    if (event.relatedTarget === null) opened.setDropping(false);
  });
  window.addEventListener('drop', (event) => {
    opened.setDropping(false);
    if (!files(event)) return;
    event.preventDefault();
    window.tay4.drop([...(event.dataTransfer?.files ?? [])]);
  });
}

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
    lists: hello.lists,
    start: hello.start,
  });
  news.offer(hello.core);
  news.listen(({ state }) => follow(state, client, opened));
  if (hello.reopened) opened.notify(problem('MSG-069'));
  opened.outputs.deliver = (output) => {
    if (output.to === 'clipboard') {
      opened.send('png' in output ? { t: 'shell.copyPicture', png: output.png } : { t: 'shell.copy', text: output.text });
      return;
    }
    const { kind, name, files } = output;
    // Таблицы — 5.9 и 6.6: молчать нельзя
    if (kind === 'table') opened.notify(problem('MSG-034', 'notReady', { severity: 'info' }), 'info');
    else opened.send({ t: 'shell.export', kind, name, files: files as ExportFile[] });
  };
  provideView(opened);
  // На macOS меню рисует система: окно присылает ей своё, когда оно меняется
  if (hello.mac) {
    let sent = '';
    window.tay4.onMenu((id) => {
      // Cmd+Z и Cmd+Shift+Z в недописанном поле — о тексте, а не о варианте (ADR-0005, раздел 2, п. 6)
      const field = document.activeElement as HTMLElement | null;
      const text = field?.dataset.draft === 'true' ? { 'edit.undo': 'undo', 'edit.redo': 'redo' }[id] : undefined;
      if (text) document.execCommand(text);
      else opened.run(id as CommandId);
    });
    opened.menu.subscribe(() => {
      const sections = opened.systemMenu;
      const text = JSON.stringify(sections);
      if (text !== sent) opened.send({ t: 'shell.menu', sections });
      sent = text;
    });
  }
  takeDrops(opened);
  mount(App, { target: document.getElementById('app') as HTMLElement, props: { menu: !hello.mac } });
  view = opened;
  for (const run of early.splice(0)) run(view);
}

void start().catch(fault);
