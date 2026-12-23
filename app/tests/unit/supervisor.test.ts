import { describe, expect, it } from 'vitest';
import type { Problem } from '../../contract';
import { Supervisor } from '../../core-host';
import type { CoreProcess } from '../../core-host';
import { LIMITS } from '../../core-host/supervisor';
import { FakeClock } from './tools';

class FakeProcess implements CoreProcess {
  killed = false;
  alive = true;
  events: Parameters<CoreProcess['on']>[0] | null = null;
  ping(n: number): void {
    if (this.alive) this.events?.pong(n);
  }
  kill(): void {
    this.killed = true;
  }
  on(events: Parameters<CoreProcess['on']>[0]): void {
    this.events = events;
  }
}

function stand() {
  const clock = new FakeClock();
  const made: FakeProcess[] = [];
  const log: string[] = [];
  const supervisor = new Supervisor(
    () => {
      const p = new FakeProcess();
      made.push(p);
      return p;
    },
    {
      ready: () => log.push('ready'),
      lost: (reason: Problem, final) => log.push(`${reason.msg} ${reason.reason}${final ? ' final' : ''}`),
    },
    clock,
  );
  supervisor.start();
  const last = () => {
    const p = made.at(-1);
    if (!p) throw new Error('процесс не запущен');
    return p;
  };
  return { clock, made, log, supervisor, last };
}

describe('надзор за ядром (ADR-0003, раздел 6)', () => {
  it('живой процесс не трогает', () => {
    const { clock, made, log, last } = stand();
    last().events?.ready();
    clock.tick(60_000);
    expect(made).toHaveLength(1);
    expect(log).toEqual(['ready']);
  });

  it('молчание 5 с — снять и запустить заново, не дожидаясь exit', () => {
    const { clock, made, log, last } = stand();
    last().events?.ready();
    clock.tick(1000);
    last().alive = false;
    clock.tick(LIMITS.silence - LIMITS.ping);
    expect(made).toHaveLength(1);
    clock.tick(LIMITS.ping * 2);
    expect(made).toHaveLength(2);
    expect(made[0]?.killed).toBe(true);
    expect(log).toEqual(['ready', 'MSG-063 coreStopped']);
    // Поздний exit прежнего процесса нового не касается
    made[0]?.events?.exit();
    last().events?.ready();
    expect(log.at(-1)).toBe('ready');
    expect(made).toHaveLength(2);
  });

  it('сон самого главного процесса молчанием не считается', () => {
    const { clock, made, last } = stand();
    last().events?.ready();
    last().alive = false;
    clock.sleep(60_000);
    expect(made).toHaveLength(1);
    last().alive = true;
    clock.tick(20_000);
    expect(made).toHaveLength(1);
  });

  it('три падения за минуту — перезапуск прекращается, «Перезапустить расчёт» помогает', () => {
    const { log, made, last, supervisor } = stand();
    for (let i = 0; i < 3; i += 1) {
      last().events?.ready();
      last().events?.exit();
    }
    expect(made).toHaveLength(3);
    expect(log.at(-1)).toBe('MSG-063 coreDisabled final');
    supervisor.start();
    expect(made).toHaveLength(4);
    last().events?.ready();
    expect(log.at(-1)).toBe('ready');
  });

  it('редкие падения не копятся', () => {
    const { clock, made, last } = stand();
    for (let i = 0; i < 6; i += 1) {
      last().events?.ready();
      clock.tick(31_000);
      last().events?.exit();
    }
    expect(made).toHaveLength(7);
  });

  it('не запустился за 30 с или умер до готовности — MSG-064 без повторов', () => {
    const slow = stand();
    slow.clock.tick(LIMITS.start);
    expect(slow.log).toEqual(['MSG-064 startTimeout final']);
    const dead = stand();
    dead.last().events?.exit();
    expect(dead.log).toEqual(['MSG-064 coreStopped final']);
    expect(dead.made).toHaveLength(1);
  });

  it('после остановки ничего не ждёт', () => {
    const { clock, last, supervisor, log } = stand();
    last().events?.ready();
    supervisor.stop();
    last().events?.exit();
    clock.tick(60_000);
    expect(log).toEqual(['ready']);
    expect(clock.pending).toBe(0);
  });
});
