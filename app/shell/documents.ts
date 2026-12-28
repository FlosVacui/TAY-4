// Действия с файлами вариантов: открыть, сохранить, автозапись, вопросы
// пользователю (FR-FIL-004…006, 009, 010). Electron здесь нет: окна, системные
// диалоги и журнал передаёт `program.ts`, поэтому всё проверяется без экрана.
import { mkdir, stat } from 'node:fs/promises';
import { basename, dirname, extname, join } from 'node:path';
import type { Clock, FileFormat, Problem, SyncCore } from '../contract';
import { problem } from '../contract';
import type { Dictionary, Key } from '../i18n';
import type { CommandReply, FileCommand, Session, SessionHost, Snapshot, Variant } from '../session';
import { Autosave } from '../session';
import type { Notice } from './bridge';
import type { Hooks, Task } from './disk';
import { DiskError, MAX_FILE, ask, readBytes, realPath, removeStale } from './disk';
import type { Late, ReadFile, Saved } from './document';
import { Document, fileProblem, numbered, readVariant } from './document';
import { Names } from './names';
import { Pulse, patient } from './pulse';

/** Что умеет только оболочка. `id` — номер сеанса. */
export interface Screen {
  /** Системный диалог «Открыть»; `null` — закрыли. */
  pickOpen(id: number, folder: string): Promise<string | null>;
  /** Системный диалог «Сохранить как». */
  pickSave(id: number, path: string, kind: 'own' | 'control2'): Promise<string | null>;
  /**
   * Вопрос: имя кнопки каталога; `null` — закрыли. Окна нет или оно зависло —
   * вопрос задаёт система. `buttons` — вместо кнопок каталога.
   */
  ask(id: number, reason: Problem, buttons?: readonly Key[]): Promise<Key | null>;
  notify(id: number, notice: Notice): void;
  /** Новое окно для сеанса. */
  open(id: number): void;
  /** Показать окно, в котором файл уже открыт. */
  activate(id: number): void;
  words(): Dictionary;
  /** Сбой самой программы: в журнал. */
  caught(error: unknown): void;
  log(action: 'read' | 'write', code: string): void;
}

interface Held {
  document: Document;
  autosave: Autosave;
  off: () => void;
  /** Идёт открытие или «Сохранить как»: второй диалог не нужен. */
  busy: boolean;
  /** Вопрос MSG-068 на экране; завершается вместе с тем, что по нему сделано. */
  asking: Promise<void> | null;
}

/** Окно занялось файлом: открывает его или пишет под этим именем. */
interface Claim {
  path: string;
  id: number;
}

/** Владелец файла, в который ещё не закончилась брошенная запись. Номера сеансов — с единицы. */
const LATE = 0;

const refusedNow: CommandReply = { ok: false, problem: problem('MSG-034', 'notReady', { severity: 'info' }) };
/** Столько сбоев подряд терпит спасение, потом вариант пишется без вопросов. */
const FAILURES = 3;
/** Знаки, которых не бывает в имени файла Windows. */
// eslint-disable-next-line no-control-regex
const FORBIDDEN = /[<>:"/\\|?*\u0000-\u001f]/g;

export class Documents {
  readonly #host: SessionHost;
  readonly #core: SyncCore;
  readonly #clock: Clock;
  readonly #screen: Screen;
  /** Папка данных (FR-FIL-008). */
  readonly #folder: string;
  readonly #hooks: Hooks | undefined;
  readonly #held = new Map<number, Held>();
  readonly #names: Names;
  /** Файлы, которые окна открывают или пишут прямо сейчас, по порядку. */
  readonly #claims: Claim[] = [];
  /** Брошенные записи: диск их ещё не закончил и может закончить когда угодно. */
  readonly #late = new Set<Late>();
  /** Вопросы, на которые диск ещё не ответил. */
  readonly #asked = new Map<string, { answer: Promise<unknown>; pulse: Pulse }>();

  constructor(
    host: SessionHost,
    core: SyncCore,
    clock: Clock,
    screen: Screen,
    folder: string,
    hooks?: Hooks,
  ) {
    this.#host = host;
    this.#core = core;
    this.#clock = clock;
    this.#names = new Names(clock);
    this.#screen = screen;
    this.#folder = folder;
    this.#hooks = hooks;
  }

  /** Начать следить за сеансом. */
  attach(id: number): void {
    const document = new Document(
      this.#core,
      {
        clock: this.#clock,
        hold: (path, work) =>
          this.#hold(path, id, async (owner) => (owner === null || owner === id) && (await work())),
        silent: (silent) => this.#silent(id, silent),
        late: (late) => {
          this.#late.add(late);
          void late.done.finally(() => this.#late.delete(late));
        },
        landed: async (path) => {
          for (const { done } of await this.#lateOn(path)) await done;
        },
      },
      this.#hooks,
    );
    const autosave = new Autosave(
      this.#clock,
      () => this.#autosave(id),
      // Причина уже в снимке: её ставит `#settle`
      () => undefined,
    );
    let known = this.#host.get(id)?.snapshot;
    const off = this.#host.subscribe(id, (snapshot: Snapshot) => {
      const before = known;
      known = snapshot;
      if (!before || snapshot.variant === before.variant || snapshot.opened !== before.opened) return;
      autosave.touch(snapshot.sliding !== null);
    });
    this.#held.set(id, { document, autosave, off, busy: false, asking: null });
  }

  /** Сеанс закрыт. */
  detach(id: number): void {
    const held = this.#held.get(id);
    held?.off();
    held?.autosave.stop();
    held?.document.close();
    this.#held.delete(id);
  }

  async run(id: number, command: FileCommand): Promise<CommandReply> {
    const held = this.#held.get(id);
    if (!held) return refusedNow;
    switch (command.t) {
      case 'file.save':
        await this.#save(id);
        break;
      case 'file.new':
      case 'file.open':
      case 'file.saveAs':
      case 'file.saveControl2':
        if (held.busy) break;
        held.busy = true;
        try {
          if (command.t === 'file.new') await this.#create(id);
          else if (command.t === 'file.open') await this.#open(id, command.window);
          else await this.#saveAs(id, command.t === 'file.saveControl2');
        } finally {
          held.busy = false;
        }
        break;
      default:
        // Последние, примеры и черновики — вместе с настройками: 4.5, 6.1
        return refusedNow;
    }
    return { ok: true, version: this.#host.get(id)?.snapshot.version ?? 0 };
  }

  /**
   * Можно ли расстаться с вариантом: отложенное записано, о незаписанном
   * спросили (MSG-062). Возвращает вариант, с которым можно расстаться: правка,
   * сделанная позже, — уже другой вариант, см. `settled`. `null` — пользователь
   * передумал.
   */
  leave(id: number): Promise<Variant | null> {
    return this.#part(id);
  }

  /** Терять нечего: всё записано или пользователь отказался именно от этого варианта. */
  settled(id: number, left?: Variant | null): boolean {
    const snapshot = this.#host.get(id)?.snapshot;
    return !snapshot?.file.dirty || snapshot.variant === left;
  }

  /**
   * Окна больше не будет. Отменить нечего, поэтому вопрос повторяется, пока
   * вариант не сохранён или пользователь сам не выбрал «Не сохранять». Если
   * спросить не удаётся — сбой за сбоем, — вариант пишется новым файлом в папку
   * данных. Возвращает его путь; `null` — обошлось без этого.
   */
  async rescue(id: number): Promise<string | null> {
    const buttons: Key[] = ['dlg.saveAs', 'dlg.dontSave'];
    for (let failures = 0; failures < FAILURES; ) {
      try {
        const left = await this.#part(id, buttons);
        if (left !== null || !this.#host.get(id)) return null;
        failures = 0;
      } catch (error) {
        this.#screen.caught(error);
        failures += 1;
      }
    }
    return this.#salvage(id);
  }

  /** Последнее средство: новый файл в папке данных, а не вышло — рядом с прежним. */
  async #salvage(id: number): Promise<string | null> {
    const [session, held] = [this.#host.get(id), this.#held.get(id)];
    if (!session || !held) return null;
    const { variant, file } = session.snapshot;
    const name = file.name ?? 'Вариант.json';
    const places = [join(this.#folder, name), ...(file.path === undefined ? [] : [file.path])];
    for (const like of places) {
      const copy = await held.document.keepOwn(variant, this.#screen.words().t('file.rescued'), like);
      this.#screen.log('write', 'path' in copy ? 'ok' : (copy.problem.reason ?? 'unknown'));
      if ('path' in copy) return copy.path;
    }
    throw new Error('Вариант не спасён');
  }

  async #part(id: number, buttons?: readonly Key[]): Promise<Variant | null> {
    for (;;) {
      const [session, held] = [this.#host.get(id), this.#held.get(id)];
      if (!session || !held) return null;
      await held.document.patiently(this.#flush(id));
      // О чужой версии уже спрашивают: ответ может всё решить
      if (held.asking) await held.asking;
      const { variant, file } = session.snapshot;
      if (!file.dirty) {
        // Поверх версии из окна легла чужая: прежняя осталась только здесь
        if (await held.document.replaced()) {
          this.#settle(id, { t: 'external' }, variant);
          await this.#external(id);
        } else if (session.snapshot.variant === variant) return variant;
        continue;
      }
      // Правку сделали, пока шла запись: файл есть, помех нет — дописать
      const writes = held.autosave.pending && !held.autosave.stopped && !held.document.silent;
      if (file.path !== undefined && !file.problem && writes) continue;
      const why = held.document.silent ? 'disk_silent' : undefined;
      const reason = problem('MSG-062', why, { args: { name: this.#nameOf(id) } });
      const answer = await this.#screen.ask(id, reason, buttons);
      // Именно тот, о котором спросили: пока окно думало, его могли поправить
      if (answer === 'dlg.dontSave') return variant;
      if (answer !== 'dlg.saveAs') return null;
      await this.#saveAs(id, false);
    }
  }

  /** Дождаться идущей записи и всего, что сделано по ответу на MSG-068. */
  async idle(id: number): Promise<void> {
    for (;;) {
      const held = this.#held.get(id);
      await held?.autosave.idle();
      await held?.document.idle();
      if (!held?.asking) return;
      await held.asking;
    }
  }

  // ---------------------------------------------------------------- запись

  async #flush(id: number): Promise<void> {
    const held = this.#held.get(id);
    await held?.autosave.flush();
    await held?.document.idle();
  }

  #nameOf(id: number): string {
    return this.#host.get(id)?.snapshot.file.name ?? this.#screen.words().t('status.unnamed');
  }

  /** Записать нынешний вариант и отметить итог в снимке, когда бы диск ни ответил. */
  async #write(id: number, replace = false): Promise<{ saved: Saved; refused: Problem | null }> {
    const [session, held] = [this.#host.get(id), this.#held.get(id)];
    if (!session || !held) return { saved: { t: 'gone' }, refused: null };
    const { opened } = session.snapshot;
    for (;;) {
      const { variant } = session.snapshot;
      const saved = await held.document.save(variant, replace);
      // Пока писали, вариант ушёл в другой файл: последняя правка нужна там. А
      // если в окне открыли другой вариант, писать больше нечего
      const same = this.#host.get(id) === session && session.snapshot.opened === opened;
      if (saved.t === 'gone' && same) {
        replace = false;
        continue;
      }
      return { saved, refused: same ? this.#settle(id, saved, variant) : null };
    }
  }

  async #autosave(id: number): Promise<Problem | null> {
    const { saved, refused } = await this.#write(id);
    if (saved.t === 'external') void this.#external(id);
    return refused;
  }

  /** Диск замолчал посреди записи или снова ответил. Правка всё это время в окне. */
  #silent(id: number, silent: boolean): void {
    const session = this.#host.get(id);
    if (!session) return;
    const reason = problem('MSG-073', undefined, { args: { name: this.#nameOf(id) }, severity: 'warning' });
    if (silent) {
      this.#screen.log('write', 'disk_silent');
      session.setFile({ problem: reason });
      this.#say(id, reason, 'warn', ['file.saveAs']);
    } else if (session.snapshot.file.problem?.msg === reason.msg) session.setFile({ problem: undefined });
  }

  /** Ctrl+S: отказ — окном, а не строкой состояния. */
  async #save(id: number, replace = false): Promise<void> {
    const held = this.#held.get(id);
    if (!held) return;
    if (held.document.path === null) {
      await this.#saveAs(id, false);
      return;
    }
    const writing = this.#write(id, replace);
    // Диск молчит: запись идёт дальше сама, а ответ пользователю — сейчас
    if (!(await held.document.patiently(writing))) {
      await this.#failed(id, problem('MSG-073', undefined, { args: { name: this.#nameOf(id) }, severity: 'warning' }));
      return;
    }
    const { saved, refused } = await writing;
    // Вопрос уже задан: на новую чужую версию ответит он же
    if (saved.t === 'external') await (held.asking ? undefined : this.#external(id));
    else if (refused) await this.#failed(id, refused);
  }

  /** Не записалось по явной команде: MSG-060 и другой файл на выбор. */
  async #failed(id: number, refused: Problem): Promise<void> {
    if ((await this.#screen.ask(id, refused)) === 'dlg.saveAs') await this.#saveAs(id, false);
  }

  /** Итог записи — в снимок. Возвращает причину, если записи не было. */
  #settle(id: number, saved: Saved, variant: Snapshot['variant']): Problem | null {
    const [session, held] = [this.#host.get(id), this.#held.get(id)];
    if (!session || !held) return null;
    if (saved.t === 'saved') {
      this.#screen.log('write', 'ok');
      const name = basename(saved.path);
      if (session.snapshot.file.path !== saved.path) {
        const claimed = this.#host.claim(id, saved.path, name);
        if (!claimed.ok) {
          // Файл уже у другого окна: писать в него дальше нельзя, вариант — «без имени»
          held.document.assign(null);
          this.#host.release(id);
          session.setFile({ name: null, path: undefined, dirty: true, problem: claimed.problem });
          return claimed.problem;
        }
      }
      // Пока шла запись, вариант могли поправить ещё раз
      const dirty = session.snapshot.variant !== variant;
      session.setFile({ dirty, problem: undefined });
      if (!dirty) held.autosave.settled();
      // О прежней чужой версии могла узнать и вторая запись, пока на вопрос уже отвечали
      if (held.autosave.stopped) held.autosave.resume();
      if (saved.moved) this.#say(id, problem('MSG-029', undefined, { args: { name }, severity: 'info' }), 'info');
      if (saved.losses.length > 0) this.#say(id, this.#lossesOf(saved.losses), 'warn', ['file.saveAs']);
      for (const note of saved.notes) this.#say(id, note, 'warn');
      return null;
    }
    if (saved.t !== 'external' && saved.t !== 'failed') return null;
    const refused =
      saved.t === 'failed'
        ? saved.problem
        : problem('MSG-068', undefined, { args: { name: this.#nameOf(id) } });
    this.#screen.log('write', refused.reason ?? 'external');
    // До решения пользователя в чужой файл не пишем
    if (saved.t === 'external') held.autosave.stop();
    // Чужая версия поверх своей: свою хранит теперь только окно
    session.setFile({ problem: refused, ...(saved.t === 'external' && { dirty: true }) });
    return refused;
  }

  /** Файл изменила другая программа: какая версия верна (MSG-068). */
  #external(id: number): Promise<void> {
    const held = this.#held.get(id);
    if (!held) return Promise.resolve();
    held.asking ??= this.#choose(id, held).finally(() => {
      held.asking = null;
    });
    return held.asking;
  }

  async #choose(id: number, held: Held): Promise<void> {
    const reason = problem('MSG-068', undefined, { args: { name: this.#nameOf(id) } });
    const { path } = held.document;
    for (;;) {
      const answer = await this.#screen.ask(id, reason);
      if (answer === 'dlg.reread') await this.#reread(id);
      else if (answer === 'dlg.saveAs') await this.#saveAs(id, false);
      // Закрыли без ответа: автозапись стоит, причина — в строке состояния
      if (answer !== 'dlg.replace') return;
      held.autosave.resume();
      // Заменить разрешили тот файл, о котором спросили
      await this.#save(id, held.document.path === path);
      // Пока заменяли, файл изменился ещё раз: спросить снова
      if (this.#host.get(id)?.snapshot.file.problem?.msg !== 'MSG-068') return;
    }
  }

  /**
   * Взять файл с диска. Если в окне не то, что в файле, — неважно, правка это или
   * версия, записанная раньше, — вариант окна сначала пишется в файл рядом.
   */
  async #reread(id: number): Promise<void> {
    const [session, held] = [this.#host.get(id), this.#held.get(id)];
    const path = held?.document.path;
    if (!session || !held || !path) return;
    const found = await this.#read(id, path);
    if (!found) return;
    let file = found;
    let kept: Variant | null = null;
    const safe = () => {
      const { variant } = session.snapshot;
      return variant === kept || held.document.alike(variant, file.variant);
    };
    // Пока писалась копия и читался файл, вариант могли поправить ещё раз
    do {
      if (safe()) continue;
      kept = session.snapshot.variant;
      const copy = await held.document.keepOwn(kept, this.#screen.words().t('file.ownEdit'));
      if ('problem' in copy) {
        this.#screen.log('write', copy.problem.reason ?? 'unknown');
        await this.#failed(id, copy.problem);
        return;
      }
      this.#screen.log('write', 'ok');
      const name = basename(copy.path);
      this.#say(id, { reason: 'own_edit_kept', args: { name }, severity: 'info' }, 'info');
    } while (!(await this.#swap(id, path, (now) => ((file = now), safe()))));
  }

  // --------------------------------------------------------------- открыть

  async #open(id: number, where: 'same' | 'new'): Promise<void> {
    const picked = await this.#screen.pickOpen(id, await this.#start(id));
    if (picked !== null) await this.openPath(id, picked, where);
  }

  /** Открыть файл: путь — из системного диалога, из окна он не приходит. */
  async openPath(id: number, picked: string, where: 'same' | 'new'): Promise<void> {
    let path: string;
    try {
      path = await this.#real(picked);
      for (let done = false; !done; ) {
        await this.#landed(path);
        done = await this.#hold(path, id, async (owner) => {
          // Пока спрашивали диск, запись в этот файл бросило другое окно
          if (owner === LATE) return false;
          if (owner !== null && (owner !== id || where === 'new')) this.#screen.activate(owner);
          else await this.#take(id, path, where);
          return true;
        });
      }
    } catch (error) {
      if (!isDisk(error)) throw error;
      await this.#unread(id, fileProblem('MSG-027', picked, error));
    }
  }

  /** Файл ничей: прочитать и показать. */
  async #take(id: number, path: string, where: 'same' | 'new'): Promise<void> {
    const file = await this.#read(id, path);
    if (!file) return;
    if (where === 'new') {
      const session = this.#host.open({ variant: file.variant, file: { name: basename(path), path } });
      // Пока файл читался, его открыли в другом окне
      if (!session) return;
      this.attach(session.id);
      this.#held.get(session.id)?.document.opened(file);
      this.#screen.open(session.id);
      this.#warn(session.id, file.warnings);
      this.#tidy(path);
      return;
    }
    for (;;) {
      const left = await this.leave(id);
      if (left === null) return;
      // Пока файл читался, прежний вариант могли поправить
      if (await this.#swap(id, path, () => this.settled(id, left))) return;
    }
  }

  /**
   * Взять файл с диска вместо прежнего варианта. Своя запись в этот же файл могла
   * ещё идти, даже если от неё отказались: её сначала дожидаются, иначе она легла
   * бы поверх прочитанного. `false` — `may` не разрешил, решать заново.
   */
  async #swap(id: number, path: string, may: (file: ReadFile) => boolean): Promise<boolean> {
    const held = this.#held.get(id);
    if (!held) return true;
    let refused: Problem | null;
    try {
      const done = await held.document.alone(
        (task) =>
          readVariant(this.#core, path, async (from) => {
            await this.#landed(from);
            return readBytes(from, MAX_FILE, task);
          }),
        (file) => {
          if ('problem' in file) return file;
          if (!may(file)) return null;
          this.#screen.log('read', 'ok');
          this.#adopt(id, file);
          return { problem: null };
        },
      );
      if (!done) return false;
      refused = done.problem;
    } catch (error) {
      if (!isDisk(error)) throw error;
      refused = fileProblem('MSG-027', path, error);
    }
    if (refused && this.#held.get(id) === held) await this.#unread(id, refused);
    return true;
  }

  async #read(id: number, path: string): Promise<ReadFile | null> {
    const read = (from: string) => patient(this.#clock, (task) => readBytes(from, MAX_FILE, task));
    const file = await readVariant(this.#core, path, read);
    if ('problem' in file) {
      await this.#unread(id, file.problem);
      return null;
    }
    this.#screen.log('read', 'ok');
    return file;
  }

  /** Файл не прочитан: прежний вариант и его файл остаются. */
  async #unread(id: number, refused: Problem): Promise<void> {
    this.#screen.log('read', refused.reason ?? 'unknown');
    await this.#screen.ask(id, refused);
  }

  /** Файл становится текущим вариантом окна. */
  #adopt(id: number, file: ReadFile): void {
    const [session, held] = [this.#host.get(id), this.#held.get(id)];
    if (!session || !held) return;
    const name = basename(file.path);
    const claimed = this.#host.claim(id, file.path, name);
    if (!claimed.ok) {
      this.#say(id, claimed.problem, 'error');
      return;
    }
    held.document.opened(file);
    session.load({ variant: file.variant, file: { name, path: file.path } });
    this.#resume(held);
    this.#warn(id, file.warnings);
    this.#tidy(file.path);
  }

  /** Убрать брошенные временные файлы; диск молчит — в другой раз. */
  #tidy(path: string): void {
    void patient(this.#clock, (task) => removeStale(path, Date.now(), task)).catch(() => undefined);
  }

  #resume(held: Held): void {
    held.autosave.settled();
    held.autosave.resume();
  }

  /** Предупреждения чтения: первые четыре и сколько осталось. */
  #warn(id: number, warnings: Problem[]): void {
    const shown = warnings.length > 5 ? warnings.slice(0, 4) : warnings;
    for (const warning of shown) this.#say(id, warning, warning.severity === 'info' ? 'info' : 'warn');
    const count = warnings.length - shown.length;
    if (count > 0) this.#say(id, { reason: 'more_warnings', args: { count }, severity: 'warning' }, 'warn');
  }

  /** «Новый вариант»: имя занимается сразу, файл — при первой правке. */
  async #create(id: number): Promise<void> {
    const [session, held] = [this.#host.get(id), this.#held.get(id)];
    if (!session || !held) return;
    for (let done = false; !done; ) {
      const left = await this.leave(id);
      if (left === null) return;
      const path = await this.#free(id);
      const start = (): boolean => {
        // Пока искали имя, прежний вариант могли поправить
        if (!this.settled(id, left)) return false;
        if (path === null) this.#host.release(id);
        else if (!this.#host.claim(id, path, basename(path)).ok) return false;
        held.document.assign(path);
        session.reset(path === null ? { name: null } : { name: basename(path), path });
        this.#resume(held);
        return true;
      };
      // Имя могло занять и другое окно: тогда ищем следующее
      done =
        path === null
          ? start()
          : await this.#hold(path, id, (owner) => Promise.resolve((owner === null || owner === id) && start()));
    }
  }

  /** Наименьший свободный номер в папке данных; `null` — папка недоступна. */
  async #free(id: number): Promise<string | null> {
    let folder: string;
    try {
      await this.#ready();
      folder = await this.#real(this.#folder);
    } catch {
      return null;
    }
    for (const path of numbered(join(folder, 'Вариант 1.json'))) {
      if (await this.#taken(path, id)) continue;
      try {
        await this.#stat(path);
      } catch (error) {
        return (error as NodeJS.ErrnoException).code === 'ENOENT' ? path : null;
      }
    }
    return null;
  }

  // ----------------------------------------------------------- чей это файл

  /**
   * Чей это файл, каким бы путём его ни назвали. Другое окно важнее своего: `id`
   * — только если больше ничей.
   */
  async ownerOf(path: string, id: number | null = null): Promise<number | null> {
    return this.#owner(path, id, this.#claims);
  }

  async #owner(path: string, id: number | null, claims: readonly Claim[]): Promise<number | null> {
    const others = claims.filter((claim) => claim.id !== id).map((claim) => [claim.path, claim.id] as const);
    const late = [...this.#late].flatMap(({ paths }) => [...paths].map((one) => [one, LATE] as const));
    const owners = await this.#names.owners(path, [...late, ...this.#host.held, ...others]);
    return owners.find((owner) => owner !== id) ?? owners[0] ?? null;
  }

  /**
   * Дождаться брошенной записи в этот файл: иначе она легла бы поверх новой. Диск
   * всё ещё молчит — отказ.
   */
  async #landed(path: string): Promise<void> {
    for (const { pulse, done } of await this.#lateOn(path)) {
      await Promise.race([done, pulse.silence()]);
      if (pulse.silent) throw new DiskError('disk_silent');
    }
  }

  /** Брошенные записи в этот файл, каким бы путём его ни назвали. */
  async #lateOn(path: string): Promise<Late[]> {
    const found: Late[] = [];
    for (const late of [...this.#late]) {
      const files = [...late.paths].map((one) => [one, LATE] as const);
      if ((await this.#names.owners(path, files)).length > 0) found.push(late);
    }
    return found;
  }

  /**
   * Вопрос диску о пути. Второй раз о том же не спрашивают, пока не ответили на
   * первый: каждый повисший вызов занимает поток. Срок уже вышел — отказ сразу.
   */
  #once<T>(what: string, path: string, work: (task: Task) => Promise<T>): Promise<T> {
    const key = `${what} ${path}`;
    let question = this.#asked.get(key);
    if (!question) {
      const pulse = new Pulse(this.#clock);
      question = { answer: pulse.run(() => work(pulse)), pulse };
      this.#asked.set(key, question);
      void question.answer.catch(() => undefined).then(() => this.#asked.delete(key));
    }
    const { answer, pulse } = question;
    if (pulse.silent) return Promise.reject(new DiskError('disk_silent'));
    return patient(this.#clock, () => answer as Promise<T>);
  }

  /** Настоящий путь. */
  #real(path: string): Promise<string> {
    return this.#once('real', path, (task) => realPath(path, task));
  }

  #stat(path: string): Promise<unknown> {
    return this.#once('stat', path, (task) => ask(task, path, () => stat(path)));
  }

  /** Папка данных на месте. */
  async #ready(): Promise<void> {
    const folder = this.#folder;
    await this.#once('mkdir', folder, (task) => ask(task, folder, () => mkdir(folder, { recursive: true })));
  }

  async #taken(path: string, id: number): Promise<boolean> {
    const owner = await this.ownerOf(path, id);
    return owner !== null && owner !== id;
  }

  /**
   * Занять файл на время работы и узнать, чей он. Ответ диска приходит не сразу,
   * поэтому сначала занять, потом спросить: из двух окон файл получит первое.
   */
  async #hold<T>(path: string, id: number, work: (owner: number | null) => Promise<T>): Promise<T> {
    const claim: Claim = { path, id };
    const earlier = [...this.#claims];
    this.#claims.push(claim);
    try {
      return await work(await this.#owner(path, id, earlier));
    } finally {
      this.#claims.splice(this.#claims.indexOf(claim), 1);
    }
  }

  // --------------------------------------------------------- сохранить как

  /** Вариант записан под новым именем? */
  async #saveAs(id: number, export2: boolean): Promise<boolean> {
    let suggested = await this.#suggest(id, export2);
    for (;;) {
      const [session, held] = [this.#host.get(id), this.#held.get(id)];
      if (!session || !held) return false;
      const picked = await this.#screen.pickSave(id, suggested, export2 ? 'control2' : 'own');
      if (picked === null) return false;
      const { path: typed, format } = formatOf(picked, export2);
      suggested = typed;
      let path: string;
      try {
        // О замене этого файла система не спрашивала: пусть спросит
        if (typed !== picked && (await this.#exists(typed))) continue;
        path = await this.#real(typed);
      } catch (error) {
        if ((await this.#screen.ask(id, fileProblem('MSG-060', typed, error))) !== 'dlg.saveAs') return false;
        continue;
      }
      const saved = await this.#saveTo(id, session, held, path, format, export2);
      if (saved.t === 'saved') return true;
      if (saved.t === 'taken') {
        const name = basename(path);
        const answer = await this.#screen.ask(id, problem('MSG-071', undefined, { args: { name } }));
        if (answer === 'dlg.goTo') this.#screen.activate(saved.owner);
        if (answer !== 'dlg.otherName') return false;
        continue;
      }
      if (saved.t === 'cancelled' || saved.t === 'unnamed' || saved.t === 'gone') return false;
      const name = basename(path);
      // Прежний файл сеанса тут ни при чём: его состояние не меняется
      const refused =
        saved.t === 'failed' ? saved.problem : problem('MSG-060', 'file_busy', { args: { name } });
      this.#screen.log('write', refused.reason ?? 'unknown');
      if ((await this.#screen.ask(id, refused)) !== 'dlg.saveAs') return false;
    }
  }

  /**
   * Записать в выбранный файл. Пока команда ждала очереди, автозапись могла
   * перевести вариант в другой файл (`.vrt` перерос, номер заняли): выбранный файл
   * нужен всё равно, поэтому `gone` при том же варианте — повод начать снова.
   */
  async #saveTo(
    id: number,
    session: Session,
    held: Held,
    path: string,
    format: FileFormat,
    export2: boolean,
  ): Promise<Saved | { t: 'taken'; owner: number }> {
    const { opened } = session.snapshot;
    let chosenOwn = false;
    const confirm = async (losses: Problem[]) =>
      (await this.#screen.ask(id, this.#lossesOf(losses))) === 'dlg.save';
    for (;;) {
      try {
        await this.#landed(path);
      } catch (error) {
        return { t: 'failed', problem: fileProblem('MSG-060', path, error) };
      }
      const saved = await this.#hold(path, id, async (owner): Promise<Saved | { t: 'taken'; owner: number }> => {
        if (owner !== null && owner !== id) return { t: 'taken', owner };
        // Вариант — нынешний: пока спрашивали диск, его могли поправить
        const { variant } = session.snapshot;
        const own = owner === id;
        chosenOwn ||= own;
        const done = await held.document.saveAs(path, format, variant, confirm, { keep: export2, own, chosenOwn });
        if (done.t !== 'saved') return done;
        if (export2) {
          this.#screen.log('write', 'ok');
          for (const note of done.notes) this.#say(id, note, 'warn');
        } else {
          held.autosave.resume();
          this.#settle(id, done, variant);
        }
        return done;
      });
      // Пока спрашивали диск, запись в этот файл бросило другое окно: дождаться и её
      if (saved.t === 'taken' && saved.owner === LATE) continue;
      const same = this.#host.get(id) === session && session.snapshot.opened === opened;
      if (saved.t !== 'gone' || !same) return saved;
    }
  }

  async #suggest(id: number, export2: boolean): Promise<string> {
    const snapshot = this.#host.get(id)?.snapshot;
    const path = snapshot?.file.path;
    if (path === undefined) {
      const title = snapshot?.variant.title.replace(FORBIDDEN, ' ').trim().slice(0, 80);
      return join(await this.#start(id), `${title || 'Вариант'}.json`);
    }
    // Системный диалог в папке, которая не отвечает, сам бы ждал её
    if (this.#held.get(id)?.document.silent) return join(await this.#start(id), basename(path));
    if (!export2) return path;
    return join(dirname(path), `${basename(path, extname(path))} — CONTROL 2.json`);
  }

  async #exists(path: string): Promise<boolean> {
    try {
      await this.#stat(path);
      return true;
    } catch (error) {
      if (error instanceof DiskError) throw error;
      return false;
    }
  }

  /** С какой папки начать диалог: где лежит файл окна, иначе папка данных. */
  async #start(id: number): Promise<string> {
    const path = this.#host.get(id)?.snapshot.file.path;
    if (path !== undefined && !this.#held.get(id)?.document.silent) return dirname(path);
    await this.#ready().catch(() => undefined);
    return this.#folder;
  }

  // ------------------------------------------------------------- сообщения

  #say(id: number, reason: Problem, kind: Notice['kind'], actions: Notice['actions'] = []): void {
    this.#screen.notify(id, { problem: reason, kind, actions });
  }

  /** MSG-059: чего формат не хранит, одной строкой. */
  #lossesOf(losses: Problem[]): Problem {
    const words = this.#screen.words();
    const items = losses.map((loss) => words.message(loss).title).join('; ');
    return problem('MSG-059', undefined, { args: { items }, severity: 'warning' });
  }
}

/** Отказ диска, а не сбой самой программы. */
const isDisk = (error: unknown): boolean => error instanceof DiskError || (error instanceof Error && 'code' in error);

/** Формат — по расширению; без него или с чужим дописывается `.json`. */
export function formatOf(path: string, export2: boolean): { path: string; format: FileFormat } {
  const extension = extname(path).toLowerCase();
  if (export2) return { path: extension === '.json' ? path : `${path}.json`, format: 'control2' };
  if (extension === '.vrt') return { path, format: 'vrt' };
  return { path: extension === '.json' ? path : `${path}.json`, format: 'v3' };
}
