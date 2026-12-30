import type { Clock, Problem, SyncCore } from '../contract';
import { CoreClient, problem } from '../contract';
import { Dispatcher } from '../core-host';
import type { AnyCommand, CommandReply, ExampleId, FileCommand, Settings, ShellCommand } from '../session';
import { DEFAULT_SETTINGS, DirectClient, Session } from '../session';
import type { TabId } from '../view';
import { AppView } from '../view';
import { localPorts } from './channel';
import { FakeEngine } from './fake-core';
import { SCENARIOS, scenario, variantOf } from './samples';

export interface Stand {
  view: AppView;
  engine: FakeEngine;
  session: Session;
  client: CoreClient;
  /**
   * Через сколько мс сеанс выполнит команду окна; сначала ноль. В программе ответ всегда не
   * сразу: сеанс живёт в главном процессе.
   */
  latency: number;
  /** Открыть сценарий: другой вариант и другие образцы. */
  open(id: string): void;
  /** «Уронить» ядро и поднять заново. */
  crash(): void;
  dispose(): void;
}

export interface StandOptions {
  scenario: string;
  settings?: Partial<Settings>;
  tab?: TabId;
  /** Показать стартовый экран. */
  start?: boolean;
}

/** Ядро здесь подставное и считать пример не может: открывается похожий сценарий. */
const EXAMPLES: Readonly<Record<ExampleId, string>> = {
  'pi-oscillatory': 'uc-05',
  'pid-delay': 'uc-04',
  'pid-two-parameters': 'uc-03a',
  'pi-saturation': 'uc-06',
  'relay-delay': 'uc-07',
  'servo-load': 'uc-06',
};

/** Задержка страниц стенда, если в адресе нет `?latency=`. */
export const LATENCY = 20;

/** Задержка из адреса страницы. */
export function latencyOf(query: URLSearchParams): number {
  const asked = Number(query.get('latency') ?? LATENCY);
  return asked >= 0 && asked <= 5000 ? asked : LATENCY;
}

/** Сеанс за очередью сообщений: команды исполняются по порядку, но позже. */
class SlowClient extends DirectClient {
  readonly #clock: Clock;
  latency = 0;

  constructor(clock: Clock, ...rest: ConstructorParameters<typeof DirectClient>) {
    super(...rest);
    this.#clock = clock;
  }

  override send(command: AnyCommand): Promise<CommandReply> {
    if (this.latency === 0) return super.send(command);
    return new Promise((done) => {
      this.#clock.setTimeout(() => void super.send(command).then(done), this.latency);
    });
  }
}

/** Окно программы целиком, только сеанс — на этой же странице, а ядро подставное. */
export function createStand(core: SyncCore, clock: Clock, options: StandOptions): Stand {
  const first = scenario(options.scenario);
  const engine = new FakeEngine(first, core, clock);
  const session = new Session(1, core, {
    variant: variantOf(first),
    file: { name: `${first.id}.json`, path: `samples/${first.id}.json` },
    settings: { ...DEFAULT_SETTINGS, ...options.settings },
  });
  session.run({ t: 'params.set', patch: first.params });

  const client = new CoreClient();
  const dispatcher = new Dispatcher(engine, clock, () => crash());
  const connect = () => {
    const [near, far] = localPorts();
    client.connect(near);
    dispatcher.connect(far);
  };

  const open = (id: string) => {
    const next = scenario(id);
    engine.scenario = next;
    session.load({ variant: variantOf(next), file: { name: `${id}.json`, path: `samples/${id}.json` } });
    session.run({ t: 'params.set', patch: next.params });
  };
  const refuse = (reason: Problem): CommandReply => ({ ok: false, problem: reason });
  const outside = (command: FileCommand | ShellCommand): CommandReply => {
    switch (command.t) {
      case 'file.example':
        open(EXAMPLES[command.id]);
        view.showExample(command.id);
        break;
      case 'file.save':
        session.setFile({ dirty: false });
        break;
      case 'shell.restartCore':
        client.expect();
        connect();
        view.setCore({ t: 'ready' });
        break;
      default:
        // Файлов и окон на странице нет: это умеет только оболочка
        return refuse(problem('MSG-034', 'notReady', { severity: 'info' }));
    }
    return { ok: true, version: session.snapshot.version };
  };

  const slow = new SlowClient(clock, session, outside);
  const view = new AppView({
    session: slow,
    core,
    client,
    clock,
    mac: false,
    version: '0.1.0',
    ...(options.start && {
      start: true,
      lists: {
        recent: SCENARIOS.slice(0, 3).map((s, id) => ({
          id,
          name: `${s.id}.json`,
          path: `samples/${s.id}.json`,
          ...(id === 2 && { problem: { reason: 'file_not_found', args: {}, severity: 'info' } as const }),
        })),
        drafts: [{ id: 'd1', name: null, at: new Date(2026, 11, 28, 18, 40).getTime() }],
        crashed: true,
      },
    }),
  });
  if (options.tab) view.selectTab(options.tab);
  // Выбор исследования экран закрывает
  if (options.start) view.openStart();
  connect();
  view.setCore({ t: 'ready' });

  const crash = () => {
    client.lose(problem('MSG-063', 'coreStopped'));
    connect();
  };
  return {
    view,
    engine,
    session,
    client,
    get latency() {
      return slow.latency;
    },
    set latency(ms) {
      slow.latency = ms;
    },
    open,
    crash,
    dispose: () => view.dispose(),
  };
}
