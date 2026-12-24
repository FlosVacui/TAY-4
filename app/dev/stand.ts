import type { Clock, Problem, SyncCore } from '../contract';
import { CoreClient, problem } from '../contract';
import { Dispatcher } from '../core-host';
import type { Key } from '../i18n';
import { Dictionary } from '../i18n';
import type { CommandReply, FileCommand, Settings, ShellCommand } from '../session';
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
        open(command.id);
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

  const words = new Dictionary(options.settings?.lang ?? 'ru');
  const view = new AppView({
    session: new DirectClient(session, outside),
    core,
    client,
    clock,
    mac: false,
    version: '0.1.0',
    ...(options.start && {
      start: {
        recent: SCENARIOS.slice(0, 3).map((s, id) => ({ id, name: `${s.id}.json`, path: `samples/${s.id}.json` })),
        examples: SCENARIOS.filter((s) => s.id.startsWith('uc-')).map((s) => ({
          id: s.id,
          title: words.t(`example.${s.id}` as Key),
          note: s.id.toUpperCase(),
        })),
        drafts: [{ id: 'd1', name: null, time: '18:40' }],
      },
    }),
  });
  if (options.tab) view.selectTab(options.tab);
  connect();
  view.setCore({ t: 'ready' });

  const crash = () => {
    client.lose(problem('MSG-063', 'coreStopped'));
    connect();
  };
  return { view, engine, session, client, open, crash, dispose: () => view.dispose() };
}
